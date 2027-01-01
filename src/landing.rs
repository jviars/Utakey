//! Home: the piece you are in, with the bar where you stopped, and beneath it
//! all your pieces. At the side are the other places, the pieces you played
//! last and this week's practice.

use macroquad::prelude::*;

use crate::i18n::say;
use crate::app::{App, Place};
use crate::cards::Card;
use crate::library::{fmt_duration, fmt_hours_minutes, PieceEntry};
use crate::chrome::{HEADER, ROW as TOP_ROW};
use crate::level;
use crate::menu::{Deed, Item, Menu, Order};
use crate::motion::towards;
use crate::pane::{visit, Gallery, Pane, Tab, View, GALLERY_W};
use crate::panels::{self, Page};
use crate::piano_room::PianoRoom;
use crate::portrait::{draw_orb, Portrait};
use crate::registry::PieceOffer;
use crate::render::gfx::{alpha, clip_to, disc, fade, field, fill, mix, rgb, ring, shadow, smooth, stroke, wash, Shape};
use crate::render::palette::{LIME, SOFT};
use crate::render::piano::PianoLayout;
use crate::render::sheet::SheetLayout;
use crate::render::words::Weight;
use crate::render::theme::theme;
use crate::studio::page::StudioPage;
use crate::ui::{draw_heart, draw_icon, Face, Icon, Lights, Scroll, Ui};
use crate::window;

/// the bar at the side, and what is left of it in a narrow window
const SIDE_W: f32 = 232.0;
const SIDE_NARROW: f32 = 64.0;
/// where everything in it begins, and where the words behind the icons do
const EDGE: f32 = 20.0;
const WORDS: f32 = 47.0;
/// how tall this week's practice is in it, and how many pieces it lists
const WEEK_H: f32 = 72.0;
const RECENT: usize = 4;
/// lines of music and gaps stop reading as one page beyond this
const MOST_W: f32 = 1680.0;
const CARD_H: f32 = 316.0;
const STRIP_H: f32 = 80.0;
const ROW: f32 = 46.0;
/// with fewer pieces than this, Home offers some more
const FEW: usize = 5;
/// the mark alone, cut out of the logo, and how tall it is shown: just as wide
/// as the icons beneath it
const MARK_H: f32 = 22.0;
/// the app is free, and here is how to help it along
const SUPPORT: &str = "https://utakey.com/support/";
/// the heart that leads there, with the mouse on it
const ROSE: Color = rgb(0xF0476C);

#[derive(Default)]
pub struct Landing {
    search: String,
    page: Scroll,
    gallery: Gallery,
    room: PianoRoom,
    studio: StudioPage,
    /// how wide the bar at the side is, 0 only its icons and 1 all of it
    open: Option<f32>,
    /// how far the plus beside New has turned into a cross
    turned: f32,
}

impl Landing {
    /// the keys to play on, where there are any
    pub fn keys(&self) -> Option<&PianoLayout> {
        self.room.keys()
    }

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
        let most = if app.gallery.is_some() { GALLERY_W } else { MOST_W };
        let w = (below.w - pad * 2.0).min(most).round();
        let x = (side + (below.w - w) / 2.0).round();

        let current = app.library.piece(&app.library.current_id).or(app.library.pieces.first()).cloned();
        let portrait = current.as_ref().and_then(|entry| app.portrait(&entry.id));
        // an extension may have a page here instead of the pieces, and
        // extensions themselves have one
        let pages = app.panels.pages();
        app.page = app.page.take().filter(|(by, id)| pages.iter().any(|p| (&p.by, &p.id) == (by, id)));
        let place = app.place;
        if place != Some(Place::Piano) {
            self.room.leave();
        }
        if place != Some(Place::Studio) {
            self.studio.leave(app);
        }
        let top = if place == Some(Place::Piano) {
            self.room.update_and_draw(app, ui, below, (x, w));
            below.y
        } else if place == Some(Place::Studio) {
            self.studio.update_and_draw(app, ui, below, (x, w));
            below.y
        } else if app.gallery.is_some() {
            self.gallery.update_and_draw(app, ui, below, (x, w))
        } else {
            let top = self.page.begin(ui, below).round();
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
            top
        };
        // the pieces go away beneath the row at the top
        let under = smooth(0.0, 12.0, below.y - top);
        if under > 0.0 {
            draw_rectangle(side, HEADER - 1.0, sw - side, 1.0, fade(theme().line, under));
        }

        // what the row at the top belongs to, whatever is clicked at the side
        let extensions = app.gallery.is_some();
        let lent = place == Some(Place::Studio) && app.is_lent();
        self.side(app, pane, ui, side, open, roomy, lights, sh, &pages);
        let left = (lights + 14.0).max(x);
        // the buttons of the window stand at the right end of it, if it has any
        let last = sw - window::taken() - 14.0;
        let right = (x + w).min(last);
        match pages.iter().find(|p| app.page.as_ref().is_some_and(|(by, id)| (by, id) == (&p.by, &p.id))) {
            Some(Page { title, .. }) => _ = ui.text(&ui.fonts.fit(title, 24.0, Weight::Semi, right - left), left, TOP_ROW + 8.5, 24.0, Weight::Semi, 1.0),
            None if place == Some(Place::Piano) => self.room.head(app, pane, ui, left, right),
            None if lent => {
                let (x, w) = StudioPage::edges(below);
                self.studio.head(app, ui, (lights + 14.0).max(x), (x + w).min(last));
            }
            None if place == Some(Place::Studio) => self.studio.head(app, ui, left, right),
            None if extensions => self.gallery.head(app, ui, left, right),
            None => self.head(app, ui, current.as_ref(), portrait.as_deref(), left, right),
        }
    }

    /// The row at the top, which on a Mac is the title bar too: what the piece
    /// is called, and at the other end a search and a way to add to the pieces
    fn head(&mut self, app: &mut App, ui: &mut Ui, entry: Option<&PieceEntry>, portrait: Option<&Portrait>, x: f32, end: f32) {
        let w = end - x;
        let field_w = (w * 0.32).clamp(130.0, 240.0);
        let search = app.shows("search");
        let field_x = if search { end - field_w } else { end + 20.0 };
        if let Some(entry) = entry {
            let room = field_x - x - 58.0 - 20.0;
            draw_orb(portrait, x, TOP_ROW - 22.0, 44.0);
            let has_composer = !entry.subtitle.is_empty();
            ui.text(&ui.fonts.fit(&entry.display_title(), 24.0, Weight::Semi, room), x + 58.0, TOP_ROW + if has_composer { 2.0 } else { 8.5 }, 24.0, Weight::Semi, 1.0);
            ui.text(&ui.fonts.fit(entry.display_subtitle(), 13.0, Weight::Regular, room), x + 58.0, TOP_ROW + 20.0, 13.0, Weight::Regular, SOFT);
        }

        if search {
            ui.text_field("search", Rect::new(field_x.round(), TOP_ROW - 19.0, field_w.round(), 38.0), &mut self.search, say("Find a piece"), Some(Icon::Search));
        } else {
            self.search.clear();
        }
    }

    // ---- the pieces ----

    fn pieces(&mut self, app: &mut App, ui: &mut Ui, x: f32, y: f32, w: f32, window: Rect) -> f32 {
        ui.text(say("Your pieces"), x, y + 18.0, 17.0, Weight::Semi, 1.0);
        if app.library.pieces.len() > 1 {
            let name = app.settings.order.name();
            let name_w = ui.fonts.width(name, 13.0, Weight::Regular);
            let sort = Rect::new(x + w - name_w - 32.0, y - 3.0, name_w + 32.0, 32.0);
            let hover = ui.hover(sort);
            fill(sort.x, sort.y, sort.w, sort.h, 9.0, fade(theme().panel, hover));
            let strength = SOFT + (1.0 - SOFT) * hover;
            ui.text(name, sort.x + 9.0, y + 17.5, 13.0, Weight::Regular, strength);
            draw_icon(Icon::Sort, sort.x + sort.w - 13.0, y + 13.0, 14.0, ui.ink(strength));
            if ui.clicked(sort) {
                let item = |order: Order| Item::new((order == app.settings.order).then_some(Icon::Tick), order.name(), Deed::Sort(order));
                app.menu = Some(Menu::under(sort, Order::ALL.map(item).into()));
            }
        }

        let wanted = crate::i18n::search_fold(self.search.trim());
        let mut y = y + 34.0;
        let pieces = listed(app, &wanted);
        if pieces.is_empty() {
            ui.text(&crate::say!("Nothing called “{query}” in your library", query = self.search.trim()), x, y + 28.0, 14.0, Weight::Regular, SOFT);
            return y + ROW;
        }
        let mut said = None;
        for piece in &pieces {
            let row = Rect::new(x - 14.0, y, w + 28.0, ROW);
            y += ROW;
            if row.overlaps(&window) {
                said = self.row(app, ui, piece, row, x, w).or(said);
            }
        }
        // over the rows, so once they are all there
        if let Some((words, at, under)) = said {
            ui.tip(words, at, under, window.x + window.w);
        }
        if !wanted.is_empty() {
            return y;
        }
        let few = app.library.pieces.len() < FEW;
        if few {
            ui.text(&crate::say!("Drop {kinds} files anywhere in this window to add them.", kinds = app.kinds_of_music()), x, y + 28.0, 13.0, Weight::Regular, SOFT);
            y += 40.0;
        }
        // what the app brings is there for whoever has little to play; what
        // an extension brings was asked for
        let offers: Vec<PieceOffer> = app.offers().filter(|o| few || o.origin != "builtin").cloned().collect();
        if offers.is_empty() {
            return y;
        }
        y += 22.0;
        ui.text(say("To start with"), x, y + 18.0, 17.0, Weight::Semi, 1.0);
        y += 34.0;
        for offer in &offers {
            let row = Rect::new(x - 14.0, y, w + 28.0, ROW);
            y += ROW;
            if row.overlaps(&window) {
                offered(app, ui, offer, row, x, w);
            }
        }
        if few {
            let row = Rect::new(x - 14.0, y, w + 28.0, ROW);
            y += ROW;
            if row.overlaps(&window) && starter(ui, say("Scales and exercises"), say("In any key, with the fingering"), say("Choose"), row, x, w) {
                app.card = Some(Card::Exercise(app.exercise));
            }
        }
        y
    }

    /// Gives what there is to say about what the mouse is on, and where
    fn row(&mut self, app: &mut App, ui: &mut Ui, piece: &PieceEntry, row: Rect, x: f32, w: f32) -> Option<(&'static str, f32, f32)> {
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
        let shows_level = w > 620.0;
        let wave_w = if shows_level { (w * 0.244).round() } else { 0.0 };
        let state_x = right - if shows_level { 244.0 } else if w > 440.0 { 210.0 } else { 92.0 };
        let name_end = if wave_w > 0.0 { state_x - 30.0 - wave_w - 36.0 } else { state_x - 20.0 };
        let (name_x, whole) = (x + 48.0, name_end - x - 48.0);
        let shows_composer = whole > 330.0 && !piece.subtitle.is_empty();
        let name_w = if shows_composer { whole * 0.56 - 12.0 } else { whole };
        let title_w = ui.text(&ui.fonts.fit(&piece.display_title(), 15.0, Weight::Semi, name_w - 24.0), name_x, cy + 5.4, 15.0, Weight::Semi, 1.0);
        // the heart of a favourite, and under the mouse the outline of one
        let heart = Rect::new(name_x + title_w + 3.0, cy - 13.0, 26.0, 26.0);
        let (heart_x, over_heart) = (heart.x + 13.0, ui.hovering(heart));
        if piece.favourite {
            draw_heart(heart_x, cy, 13.0, theme().ink);
        } else if hover > 0.0 {
            draw_icon(Icon::Heart, heart_x, cy, 14.0, ui.ink(if over_heart { 1.0 } else { SOFT * hover }));
        }
        if shows_composer {
            let composer_x = name_x + whole * 0.56;
            ui.text(&ui.fonts.fit(piece.display_subtitle(), 14.0, Weight::Regular, name_end - composer_x), composer_x, cy + 5.0, 14.0, Weight::Regular, SOFT);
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
        let mut said = over_heart.then_some((if piece.favourite { say("No longer a favourite") } else { say("Add to favourites") }, heart_x, cy + 16.0));
        // how hard it is: five steps, as many of them dark
        if let Some(hard) = piece.level.filter(|_| shows_level) {
            let (from, step) = (right - 124.0, level::step(hard));
            for i in 0..level::WORDS.len() {
                let h = 5.0 + 2.0 * i as f32;
                fill(from + 5.0 * i as f32, cy + 6.5 - h, 3.0, h, 1.0, if i < step { ui.ink(0.85) } else { ui.ink(0.16) });
            }
            if ui.hovering(Rect::new(from - 6.0, cy - 14.0, 35.0, 28.0)) {
                said = Some((level::word(hard), from + 11.5, cy + 16.0));
            }
        }
        let dots = Rect::new(right - 33.0, cy - 17.0, 34.0, 34.0);
        if ui.icon(right - 16.0, cy, Icon::More) {
            app.menu = Some(Menu::about_piece(app, piece, dots, false));
        } else if ui.clicked(heart) {
            app.toggle_favourite(&piece.id);
        } else if ui.clicked(row) {
            app.open_or_say(&piece.id);
        }
        said
    }

    // ---- the side ----

    #[allow(clippy::too_many_arguments)]
    fn side(&mut self, app: &mut App, pane: &mut Pane, ui: &mut Ui, w: f32, open: f32, roomy: bool, lights: f32, sh: f32, pages: &[Page]) {
        // the coloured buttons of a Mac don't fit over the narrow one, which
        // then begins beneath them
        let shut = 1.0 - open;
        let (ceiling, name) = if lights > 0.0 { ((HEADER * shut).round(), HEADER + 8.0 + (22.0 * shut).round()) } else { (0.0, TOP_ROW) };
        draw_rectangle(0.0, ceiling, w, sh, theme().bar);
        draw_rectangle(w - 1.0, ceiling, 1.0, sh, theme().line);
        let words = smooth(0.55, 1.0, open);
        // everything in it begins at one edge, that of the coloured buttons
        app.mark.draw(EDGE + 9.0 + 3.0 * shut, name - MARK_H / 2.0, MARK_H);
        ui.text("Utakey", WORDS, name + 5.5, 15.0, Weight::Semi, words);
        let mut y = name + 25.0;
        // right behind the word, and in the middle once the word is gone
        let word = ui.fonts.width(say("New"), 14.0, Weight::Semi);
        let plus = w / 2.0 + (EDGE + word + 13.0 - w / 2.0) * open;
        let new = Rect::new(12.0, y, plus + 2.0, 36.0);
        y += 39.0;
        let is_open = app.menu.as_ref().is_some_and(|menu| menu.is_from(new));
        self.turned = towards(self.turned, is_open as u8 as f32, ui.step(), 13.0);
        if new_line(ui, new, plus, self.turned, words) {
            app.menu = Some(Menu::of_new_things(app, new));
        }
        let line = |y: f32| Rect::new(12.0, y, w - 24.0, 36.0);
        let places = [
            (Icon::Home, say("Home"), !app.is_away()),
            (Icon::Keys, say("Piano"), app.place == Some(Place::Piano)),
            (Icon::Roll, say("Studio"), app.place == Some(Place::Studio)),
            (Icon::Tiles, say("Extensions"), app.gallery.is_some()),
        ];
        for (icon, name, here) in places {
            if place_line(ui, icon, name, line(y), here, open, words) {
                match icon {
                    Icon::Home => app.show_pieces(),
                    Icon::Keys => app.show_place(Place::Piano),
                    Icon::Roll => app.show_place(Place::Studio),
                    _ => app.show_extensions(View::All),
                }
            }
            y += 38.0;
        }
        // Settings open over whatever is there and are no place to be, so
        // they are apart from those, at the foot
        let row = sh - 50.0;
        let mut settings = row;
        let mut beside = 0.0;
        if roomy {
            // pushing the bar aside: at the end of the same row, which it has
            // to itself once there is no room beside the icon
            if ui.chevrons((w - 29.0 + (29.0 - SIDE_NARROW / 2.0) * shut).round(), row + 18.0, open * 2.0 - 1.0) {
                app.settings.sidebar ^= true;
                app.unsaved = true;
            }
            settings -= (38.0 * shut).round();
            beside = (38.0 * open).round();
        }
        let settings = settings.max(y);
        if place_line(ui, Icon::Tune, say("Settings"), Rect { w: w - 24.0 - beside, ..line(settings) }, false, open, words) {
            pane.open(Tab::General);
        }
        let support = settings - 38.0;
        if support >= y && support_line(ui, line(support), open, words) {
            visit(app, SUPPORT);
        }
        for page in pages {
            if y + 38.0 > support {
                break;
            }
            let here = app.page.as_ref().is_some_and(|(by, id)| (by, id) == (&page.by, &page.id));
            if place_line(ui, page.icon, &page.title, line(y), here, open, words) {
                app.go_to_page(page.by.clone(), page.id.clone());
            }
            y += 38.0;
        }
        if words == 0.0 {
            return;
        }
        // from the foot up: this week's practice, the small ones of
        // extensions, and your last pieces in what is left
        let mut foot = support - 4.0;
        // a day by itself is no row yet
        let running = app.library.days_in_a_row(miniquad::date::now());
        let tall = WEEK_H + if running > 1 { 22.0 } else { 0.0 };
        if app.shows("week") && foot - tall > y {
            foot -= tall;
            week(app, ui, Rect::new(EDGE, foot, w - EDGE * 2.0, WEEK_H), words);
            if running > 1 {
                ui.text(&crate::say!("{n} days in a row", n = running), EDGE, foot + WEEK_H + 5.0, 13.0, Weight::Regular, SOFT * words);
            }
        }
        if open == 1.0 {
            foot = panels::at_the_side(app, ui, 12.0, w - 25.0, foot - 4.0, y + 12.0);
        }
        if app.shows("recent") {
            recent(app, ui, Rect::new(12.0, y, w - 24.0, foot - y), words);
        }
    }
}

/// What opens the menu of new things: the word, and behind it a plus around
/// `x` that turns into a cross while the menu is there
fn new_line(ui: &mut Ui, line: Rect, x: f32, turned: f32, words: f32) -> bool {
    // no box around it, not even under the mouse: only the plus gets darker
    let hover = ui.hover(line).max(turned);
    if words > 0.0 {
        ui.text(say("New"), EDGE - 1.0, line.y + 23.0, 14.0, Weight::Semi, words);
    }
    let centre = vec2(x, line.y + 18.0);
    // a cross reads smaller than a plus of the same size
    let arm = 5.4 + 0.6 * turned;
    for side in [0.0, 0.5] {
        let way = Vec2::from_angle((side + 0.25 * turned) * std::f32::consts::PI) * arm;
        stroke(&[centre - way, centre + way], false, 1.5, ui.ink(SOFT + (1.0 - SOFT) * hover));
    }
    ui.clicked(line)
}

/// one of the places in the bar at the side
fn place_line(ui: &mut Ui, icon: Icon, name: &str, line: Rect, here: bool, open: f32, words: f32) -> bool {
    let hover = ui.hover(line);
    if here || hover > 0.0 {
        Shape::new(line, 9.0).fill(if here { theme().chosen } else { ui.ink(0.035 * hover) });
    }
    let strength = if here { 1.0 } else { 0.8 };
    draw_icon(icon, EDGE + 8.0 + (1.0 - open) * 4.0, line.y + 18.0, 18.0, ui.ink(strength));
    if words > 0.0 {
        let weight = if here { Weight::Semi } else { Weight::Medium };
        ui.text(&ui.fonts.fit(name, 14.0, weight, line.x + line.w - 8.0 - WORDS), WORDS, line.y + 23.0, 14.0, weight, strength * words);
    }
    ui.clicked(line)
}

/// The way to give something back. A line like the others until the mouse is
/// on it: then its heart fills.
fn support_line(ui: &mut Ui, line: Rect, open: f32, words: f32) -> bool {
    let clicked = place_line(ui, Icon::Heart, say("Support"), line, false, open, words);
    let on = ui.hovering(line);
    let warm = ui.glow(line, Lights::Warm, on);
    if warm > 0.0 {
        let (x, y) = (EDGE + 8.0 + (1.0 - open) * 4.0, line.y + 18.0);
        draw_heart(x, y, 18.0, fade(ROSE, warm));
        draw_icon(Icon::Heart, x, y, 18.0, fade(ROSE, warm));
    }
    clicked
}

/// a piece you could have
fn offered(app: &mut App, ui: &mut Ui, offer: &PieceOffer, row: Rect, x: f32, w: f32) {
    if starter(ui, offer.display_title(), offer.display_composer(), say("Add"), row, x, w) {
        app.add_offer(offer);
    }
}

/// a line with something to begin with, and a button for it
fn starter(ui: &mut Ui, title: &str, about: &str, does: &str, row: Rect, x: f32, w: f32) -> bool {
    let cy = row.y + ROW / 2.0;
    let hover = ui.hover(row);
    if hover > 0.0 {
        Shape::new(row, 12.0).fill(fade(theme().panel, hover));
    }
    ring(x + 15.0, cy, 14.5, 1.0, ui.ink(0.2));
    draw_icon(Icon::Plus, x + 15.0, cy, 14.0, ui.ink(SOFT + (1.0 - SOFT) * hover));
    let button = ui.button_width(None, does);
    // the same for every line, so that the words stand under each other
    let whole = w - 48.0 - ui.button_width(None, say("Choose")) - 20.0;
    let name_w = if whole > 330.0 { whole * 0.483 - 18.0 } else { whole };
    ui.text(&ui.fonts.fit(title, 15.0, Weight::Semi, name_w), x + 48.0, cy + 5.4, 15.0, Weight::Semi, 1.0);
    if whole > 330.0 {
        ui.text(&ui.fonts.fit(about, 14.0, Weight::Regular, whole * 0.5), x + 48.0 + whole * 0.483, cy + 5.0, 14.0, Weight::Regular, SOFT);
    }
    ui.button(Rect::new(x + w - button, cy - 17.0, button, 34.0), None, does, Face::Plain) || ui.clicked(row)
}

/// the pieces with `wanted` in their names, in the order you chose
fn listed(app: &App, wanted: &str) -> Vec<PieceEntry> {
    let has = |text: &str| crate::i18n::search_fold(text).contains(wanted);
    let mut pieces: Vec<PieceEntry> = app.library.pieces.iter().filter(|p| has(&p.title) || has(&p.subtitle) || has(&p.display_title()) || has(p.display_subtitle())).cloned().collect();
    pieces.sort_by(|a, b| {
        let order = match app.settings.order {
            Order::Title => std::cmp::Ordering::Equal,
            Order::Added => b.added_at.total_cmp(&a.added_at),
            Order::Favourites => b.favourite.cmp(&a.favourite),
            // what hasn't been read yet comes last
            Order::Easiest => a.level.unwrap_or(9.0).total_cmp(&b.level.unwrap_or(9.0)),
            Order::Length => b.duration.total_cmp(&a.duration),
            Order::Reached => reached(b).1.total_cmp(&reached(a).1),
            // what has just been added is what you are about to play
            Order::LastPlayed => b.last_played.unwrap_or(b.added_at).total_cmp(&a.last_played.unwrap_or(a.added_at)),
        };
        order.then_with(|| crate::i18n::search_fold(&a.display_title()).cmp(&crate::i18n::search_fold(&b.display_title())))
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
            ui.centred(say("The file of this piece is missing. Add it again to repair it."), page.x + page.w / 2.0, page.y + page.h / 2.0, 14.0, Weight::Regular, SOFT);
        }
        None => {}
    }

    let strip = Rect::new(rect.x + 5.0, rect.y + rect.h - STRIP_H - 5.0, rect.w - 10.0, STRIP_H);
    shadow(Rect::new(strip.x, strip.y + 1.0, strip.w, strip.h), 17.0, 5.0, Color::new(0.0, 0.0, 0.0, 0.12));
    Shape::new(strip, 17.0).fill(theme().page);
    let cy = strip.y + STRIP_H / 2.0;
    let mut go = ui.play_button(strip.x + 40.0, cy, 24.0, false).then_some(None);

    let started = entry.started() && second > 0.0;
    let title = if started { crate::say!("Play from bar {bar}", bar = bar + 1) } else { say("Play").to_string() };
    let how = app.practice_words();
    let words_x = strip.x + 82.0;
    let words_w = ui.text(&title, words_x, cy - 3.6, 15.0, Weight::Semi, 1.0).max(ui.text(&how, words_x, cy + 15.0, 13.0, Weight::Regular, SOFT)).max(150.0);

    let dots = Rect::new(strip.x + strip.w - 56.0, cy - 18.0, 36.0, 36.0);
    if ui.button(dots, Some(Icon::More), "", Face::Plain) {
        app.menu = Some(Menu::about_piece(app, entry, dots, false));
    }
    let time = if started { crate::say!("{position} of {duration}", position = fmt_duration(second), duration = fmt_duration(entry.duration)) } else { fmt_duration(entry.duration) };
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
    // the corners of the card are round, and those of what follows aren't
    let page = Rect::new(page.x, page.y + 7.0, page.w, page.h - 7.0);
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

/// The pieces you played last, as many as there is room for. With only one
/// piece there is nothing to choose from.
fn recent(app: &mut App, ui: &mut Ui, room: Rect, words: f32) {
    const HEAD: f32 = 46.0;
    const LINE: f32 = 34.0;
    let fit = ((room.h - HEAD - 12.0) / LINE).max(0.0) as usize;
    if fit == 0 || app.library.pieces.len() < 2 {
        return;
    }
    let pieces: Vec<(String, String)> = app.library.recent().into_iter().take(fit.min(RECENT)).map(|p| (p.id.clone(), p.display_title().to_string())).collect();
    ui.text(say("Recent"), EDGE, room.y + 36.0, 12.0, Weight::Regular, SOFT * words);
    for (i, (id, title)) in pieces.iter().enumerate() {
        let line = Rect::new(room.x, room.y + HEAD + i as f32 * LINE, room.w, LINE);
        let (hover, cy) = (ui.hover(line), line.y + LINE / 2.0);
        if hover > 0.0 {
            Shape::new(line, 9.0).fill(ui.ink(0.035 * hover));
        }
        match app.portrait(id) {
            Some(portrait) => portrait.draw_orb(EDGE, cy - 9.0, 18.0, words),
            None => draw_orb(None, EDGE, cy - 9.0, 18.0),
        }
        if hover > 0.0 {
            // as in the list: the ball turns into the way to play it
            disc(EDGE + 9.0, cy, 9.0, fade(theme().ink, hover));
            draw_icon(Icon::Play, EDGE + 9.0, cy, 8.0 * (0.6 + 0.4 * hover), fade(theme().page, hover));
        }
        let strength = 0.8 + 0.2 * hover;
        ui.text(&ui.fonts.fit(title, 14.0, Weight::Medium, room.x + room.w - 8.0 - WORDS), WORDS, cy + 5.0, 14.0, Weight::Medium, strength * words);
        if ui.clicked(line) {
            app.open_or_say(id);
        }
    }
}

/// this week's practice: the total, and day by day
fn week(app: &App, ui: &mut Ui, rect: Rect, words: f32) {
    let now = miniquad::date::now();
    let days = app.library.week_minutes(now);
    let most = days.iter().copied().fold(20.0, f32::max);
    let (gap, foot) = (4.0, rect.y + 54.0);
    let step = (rect.w + gap) / 7.0;

    // the day under the mouse has the word
    let over = |i: usize| Rect::new(rect.x + i as f32 * step, rect.y + 28.0, step, 34.0);
    let pointed = (0..7).find(|i| ui.hovering(over(*i)));
    let names = [say("Monday"), say("Tuesday"), say("Wednesday"), say("Thursday"), say("Friday"), say("Saturday"), say("Sunday")];
    let (what, minutes) = pointed.map_or((say("This week"), app.library.week_total_minutes(now)), |i| (names[i], days[i]));
    ui.text(what, rect.x, rect.y + 19.5, 13.0, Weight::Regular, SOFT * words);
    ui.text_right(&fmt_hours_minutes(minutes), rect.x + rect.w, rect.y + 19.5, 13.0, Weight::Semi, words);

    for (i, day) in days.into_iter().enumerate() {
        let some = day >= 0.5;
        let h = if some { (18.0 * day / most).max(5.0) } else { 3.0 };
        let faint = pointed.is_some_and(|p| p != i);
        let tone = if !some { theme().edge } else if faint { theme().idle } else { theme().ink };
        fill(rect.x + i as f32 * step, foot - h, step - gap, h, 3.0, fade(tone, words));
    }
}


/// how far into a piece you have got, in words and 0..1
pub fn reached(piece: &PieceEntry) -> (String, f32) {
    if piece.finished() {
        (say("Played through").into(), 1.0)
    } else if !piece.started() {
        (say("Not started").into(), 0.0)
    } else {
        let bar = piece.furthest_bar + 1;
        let total = piece.total_bars.max(bar);
        (crate::say!("Bar {bar} of {total}", bar = bar, total = total), (piece.furthest_second / piece.duration.max(1.0)).clamp(0.0, 1.0))
    }
}
