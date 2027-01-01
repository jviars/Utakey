//! The Settings window, the one place for everything there is to set. It lies in
//! the middle and is the same wherever you open it. In the player the music goes
//! on behind it, so what you change is heard at once, and the picture in the
//! Look section follows it. Extensions are a section of it only there: Home has a
//! page for them.

mod extensions;
mod gallery;
mod general;
mod seek;

use macroquad::prelude::*;

use crate::app::incoming::{Arrived, PICTURES};
use crate::i18n::say;
use crate::app::looks::PARTS;
use crate::app::{piano_of, App, Screen};
use crate::cards;
use crate::cover::Leaves;
use crate::film::opaque;
use crate::labels::LabelKind;
use crate::library::fmt_duration;
use crate::input::{Moved, Role, Touch};
use crate::lift::Lift;
use crate::pianos::Piano;
use crate::portrait::busiest_moment;
use crate::practice::{HandChoice, PracticeMode};
use crate::registry::{hex_color, WallpaperDef, PAPER, YOUR_PICTURE, YOUR_THEME};
use crate::motion::{settle, towards, Backdrop};
use crate::render::gfx::{alpha, disc, draw_into, fade, fill, mix, ring, round_off, Shape};
use crate::render::palette::{LIME, SOFT};
use crate::render::piano::PianoLayout;
use crate::render::scene::{Scene, Show};
use crate::render::sheet::{Open, SheetLayout};
use crate::render::words::{Fonts, Weight};
use crate::render::theme::{hex, theme, Colours, Theme};
use crate::reverb::{Answer, Room};
use crate::settings::{AirEffect, NoteEffect, NoteShape, NoteStyle, Settings, Shading};
use crate::ui::{draw_icon, Face, Icon, Lights, Scroll, Ui};
pub use seek::plain;
use seek::Seek;

pub use extensions::{add as add_extension, show as show_folder, visit, View};
pub use gallery::{Gallery, MOST_W as GALLERY_W};

const LAYER: u8 = 5;
/// the list of sections, when there is room for one
const LIST: f32 = 216.0;
/// the field to look for a setting with, and what it is known by
const FIELD: f32 = 36.0;
const SEEK: &str = "find-setting";
/// room at either side of the settings
const PAD: f32 = 28.0;
/// how tall the picture of the player is above the Look settings
const PREVIEW: f32 = 250.0;
/// points across the picture for every point it is shown at
const SHRUNK: f32 = 2.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    General,
    Practice,
    Look,
    Sound,
    Keyboard,
    Shortcuts,
    Extensions,
    Data,
    About,
}

impl Tab {
    pub const ALL: [Tab; 9] = [Tab::General, Tab::Practice, Tab::Look, Tab::Sound, Tab::Keyboard, Tab::Shortcuts, Tab::Extensions, Tab::Data, Tab::About];

    /// what the section is called in the interface
    pub fn name(self) -> &'static str {
        match self {
            Tab::General => say("General"),
            Tab::Practice => say("Practice"),
            Tab::Look => say("Look"),
            Tab::Sound => say("Sound"),
            Tab::Keyboard => say("Keyboard"),
            Tab::Shortcuts => say("Shortcuts"),
            Tab::Extensions => say("Extensions"),
            Tab::Data => say("Your data"),
            Tab::About => say("About"),
        }
    }

    /// the stable English name extensions and assistants use
    pub fn machine_name(self) -> &'static str {
        match self {
            Tab::General => "General",
            Tab::Practice => "Practice",
            Tab::Look => "Look",
            Tab::Sound => "Sound",
            Tab::Keyboard => "Keyboard",
            Tab::Shortcuts => "Shortcuts",
            Tab::Extensions => "Extensions",
            Tab::Data => "Your data",
            Tab::About => "About",
        }
    }

    /// what an extension calls it, in one word
    pub fn id(self) -> String {
        format!("{self:?}").to_lowercase()
    }

    fn icon(self) -> Icon {
        match self {
            Tab::General => Icon::Cog,
            Tab::Practice => Icon::Practice,
            Tab::Look => Icon::Look,
            Tab::Sound => Icon::Sound,
            Tab::Keyboard => Icon::Keys,
            Tab::Shortcuts => Icon::Keyed,
            Tab::Extensions => Icon::Tiles,
            Tab::Data => Icon::Archive,
            Tab::About => Icon::About,
        }
    }

    /// by that word
    pub fn called(name: &str) -> Option<Tab> {
        Tab::ALL.into_iter().find(|tab| tab.id().eq_ignore_ascii_case(name))
    }

    /// Those that Settings has here: on Home extensions have a page of their own
    fn on(screen: Screen) -> impl Iterator<Item = Tab> {
        Tab::ALL.into_iter().filter(move |tab| screen == Screen::Player || *tab != Tab::Extensions)
    }
}

/// the player in small, showing what the settings do
struct Preview {
    target: RenderTarget,
    scene: Scene,
    copying: Material,
    /// the piece it plays, and from where
    from: Option<(String, f32)>,
    backdrop: Backdrop,
    /// where its sheet music is open
    page: Open,
}

/// something that has just come, with a ring around it for a while
struct New {
    /// the sound or the wallpaper it is
    id: String,
    /// how long yet, in seconds
    left: f32,
    /// has it been brought into view?
    seen: bool,
}

pub struct Pane {
    shown: Option<Tab>,
    /// the section to come back to
    last: Tab,
    scrolls: [Scroll; 9],
    /// what is being looked for, and what it was when its first results came
    wanted: String,
    sought: String,
    found: Scroll,
    /// the page of the Extensions section that shows
    view: View,
    preview: Option<Preview>,
    /// how far a section just chosen has come in, 0..1
    turned: f32,
    /// where the mark of the chosen section is, on its way to the next
    mark: Option<f32>,
    new: Option<New>,
}

impl Default for Pane {
    fn default() -> Self {
        Pane {
            shown: None,
            last: Tab::Practice,
            scrolls: Default::default(),
            wanted: String::new(),
            sought: String::new(),
            found: Scroll::default(),
            view: View::All,
            preview: None,
            turned: 1.0,
            mark: None,
            new: None,
        }
    }
}

impl Pane {
    pub fn open(&mut self, tab: Tab) {
        self.shown = Some(tab);
        self.last = tab;
        self.wanted.clear();
    }

    /// start typing what to look for, without a click
    pub fn seek(&mut self, ui: &mut Ui) {
        if self.shown.is_none() {
            self.shown = Some(self.last);
        }
        ui.type_in(SEEK);
    }

    fn is_seeking(&self) -> bool {
        !self.wanted.trim().is_empty()
    }

    /// the page about one extension, or the list of them all
    pub fn open_extension(&mut self, id: Option<&str>) {
        self.open(Tab::Extensions);
        self.turn_to(id.map_or(View::All, |id| View::One(id.to_string())));
    }

    /// how to make one
    pub fn open_making(&mut self) {
        self.open(Tab::Extensions);
        self.turn_to(View::Making);
    }

    fn turn_to(&mut self, view: View) {
        self.view = view;
        self.scrolls[Tab::Extensions as usize] = Scroll::default();
        self.turned = 0.25;
    }

    pub fn toggle(&mut self) {
        if !self.close() {
            self.shown = Some(self.last);
        }
    }

    pub fn is_open(&self) -> bool {
        self.shown.is_some()
    }

    /// false if it wasn't open
    pub fn close(&mut self) -> bool {
        self.wanted.clear();
        self.shown.take().is_some()
    }

    /// What Escape does: first it is done with looking for something, then with
    /// Settings. False if there was nothing to be done with.
    pub fn step_back(&mut self) -> bool {
        if self.is_open() && self.is_seeking() {
            self.wanted.clear();
            return true;
        }
        self.close()
    }

    /// On Home there is no section for extensions: what would open it, a key,
    /// the menu bar or an agent, leads to their own page.
    fn lead_on(&mut self, app: &mut App) {
        if app.screen == Screen::Library && self.last == Tab::Extensions {
            self.last = Tab::Practice;
            if self.shown.take().is_some() {
                app.show_extensions(std::mem::take(&mut self.view));
            }
        }
    }

    /// Something was added: here it is
    fn welcome(&mut self, app: &mut App) {
        const RINGED: f32 = 3.0;
        let (tab, id) = match app.arrived.take() {
            None => return,
            Some(Arrived::Extension(id)) => return self.open_extension(id.as_deref()),
            Some(Arrived::Sound) => (Tab::Sound, app.settings.sound_id.clone()),
            Some(Arrived::Picture) => (Tab::Look, YOUR_PICTURE.into()),
        };
        if self.shown != Some(tab) {
            self.turned = 0.25;
        }
        self.open(tab);
        self.new = Some(New { id, left: RINGED, seen: false });
    }

    /// move on by `step` seconds
    pub fn step(&mut self, step: f32) {
        self.turned = (self.turned + step / 0.16).min(1.0);
        if let Some(new) = &mut self.new {
            new.left -= step;
        }
        if !self.is_open() {
            (self.mark, self.turned, self.new) = (None, 1.0, None);
        }
    }

    fn rect(&self, sw: f32, sh: f32) -> Rect {
        let (w, h) = (900f32.min(sw - 48.0).round(), 760f32.min(sh - 48.0).round());
        Rect::new(((sw - w) / 2.0).round(), ((sh - h) / 2.0).round(), w, h)
    }

    /// before anything answers the mouse
    pub fn announce(&self, ui: &mut Ui, sw: f32, sh: f32) {
        if self.is_open() {
            ui.cover(LAYER, Rect::new(0.0, 0.0, sw, sh));
        }
    }

    /// The picture for the Look section. It is made before the window is drawn:
    /// only one of the two can be drawn on at a time.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(&mut self, app: &mut App, fonts: &Fonts, clock: f32, dt: f32, step: f32, sw: f32, sh: f32) {
        self.welcome(app);
        self.lead_on(app);
        if self.shown != Some(Tab::Look) || self.is_seeking() {
            return;
        }
        let w = self.preview_width(self.rect(sw, sh));
        let size = vec2(w, PREVIEW) * SHRUNK;
        let scale = screen_dpi_scale();
        let pixels = size * scale;
        if self.preview.as_ref().is_none_or(|p| (p.target.texture.width() - pixels.x.round()).abs() > 0.5) {
            // twice as many pixels as it is shown with, which smooths its edges
            let target = render_target(pixels.x.round() as u32, pixels.y.round() as u32);
            target.texture.set_filter(FilterMode::Linear);
            self.preview = opaque().ok().map(|copying| Preview { target, scene: Scene::default(), copying, from: None, backdrop: Backdrop::default(), page: Open::default() });
        }
        let paper = app.paper();
        let palette = app.palette();
        let Some(preview) = &mut self.preview else { return };
        const LONG: f32 = 9.0;
        let id = &app.song.piece_id;
        if preview.from.as_ref().is_none_or(|(piece, _)| piece != id) {
            preview.from = Some((id.clone(), busiest_moment(&app.song.score, LONG)));
        }
        // what plays right now, or else a stretch with much to see
        let t = match app.screen {
            Screen::Player if app.is_playing() => app.seen(),
            _ => preview.from.as_ref().map_or(0.0, |f| f.1) + clock % LONG,
        };
        let blend = preview.backdrop.blend(step, &app.settings.wallpaper_id, paper.as_ref(), palette, app.settings.darken);
        let bars = app.sheet.eng.bar_times().to_vec();
        let show = Show {
            size,
            palette: blend.palette,
            paper,
            before: blend.before,
            darken: blend.darken,
            look: &app.settings,
            score: &app.song.score,
            fingers: app.song.fingers(&app.settings),
            bars: &bars,
            fonts,
            t,
            clock,
            dt,
            held: &[],
            expected: &[],
            top: 0.0,
            yours: None,
        };
        // the player has the same sheet music open, at another place
        let open = app.sheet.turn_to(preview.page);
        let (scene, sheet) = (&mut preview.scene, &mut app.sheet);
        draw_into(&preview.target, scale, || {
            let piano = PianoLayout::new(size.x, size.y, show.look.keys_for(show.score));
            let layout = show.look.sheet_music.then(|| SheetLayout::new(8.0, size.x, size.y, &sheet.eng));
            scene.draw(&show, &piano, layout.as_ref().map(|layout| (sheet, layout)));
        });
        preview.page = app.sheet.turn_to(open);
    }

    fn preview_width(&self, rect: Rect) -> f32 {
        rect.w - side(rect.w) - 56.0
    }

    pub fn update_and_draw(&mut self, app: &mut App, ui: &mut Ui, sw: f32, sh: f32) {
        let Some(mut tab) = self.shown else { return };
        ui.on_layer(LAYER);
        let mut rect = self.rect(sw, sh);
        rect.y += ui.rise;
        ui.dim(sw, sh);
        if !rect.contains(ui.mouse) && ui.pressed(Rect::new(0.0, 0.0, sw, sh)) {
            self.close();
        }
        ui.sheet(rect, 20.0);
        let before = tab;
        let view = self.list(app, ui, rect, &mut tab);
        if self.is_open() && tab != before {
            self.open(tab);
            // a frame with nothing in it would be a flicker
            self.turned = 0.25;
        }
        if self.is_seeking() {
            self.results(app, ui, view);
        } else {
            self.section(app, ui, view, tab, rect.y + 56.0);
        }
        ui.on_layer(0);
    }

    /// one section, coming in from just below, out of the white
    fn section(&mut self, app: &mut App, ui: &mut Ui, view: Rect, tab: Tab, top_of_all: f32) {
        let missing = 1.0 - settle(self.turned);
        let mut scroll = std::mem::take(&mut self.scrolls[tab as usize]);
        let top = scroll.begin(ui, view);
        let mut page = Page::new(ui, view.x + PAD, top + 14.0 + (missing * 10.0).round(), view.w - PAD * 2.0);
        page.new = self.new.as_ref().map(|new| (new.id.clone(), new.left.clamp(0.0, 1.0)));
        let next = draw_section(tab, app, &mut page, &self.view);
        let (foot, place) = (page.y - (missing * 10.0).round(), page.new_at);
        scroll.end(ui, view, foot + 16.0);
        if let Some((new, place)) = self.new.as_mut().filter(|new| !new.seen).zip(place) {
            scroll.bring(view, place);
            new.seen = true;
        }
        self.scrolls[tab as usize] = scroll;
        if let Some(view) = next {
            self.turn_to(view);
        }
        if missing > 0.0 {
            // from under the name of the section, so over the picture as well
            draw_rectangle(view.x, top_of_all, view.w, view.y + view.h - top_of_all, alpha(theme().page, missing));
        }
    }

    /// what fits the words being looked for, out of all the sections
    fn results(&mut self, app: &mut App, ui: &mut Ui, view: Rect) {
        if self.sought != self.wanted {
            self.sought = self.wanted.clone();
            self.found = Scroll::default();
        }
        let mut scroll = std::mem::take(&mut self.found);
        let top = scroll.begin(ui, view);
        let mut page = Page::new(ui, view.x + PAD, top + 8.0, view.w - PAD * 2.0);
        page.seek = Seek::of(&self.wanted);
        let mut extension = None;
        for tab in Tab::ALL {
            page.seek.enter(tab);
            let (before, found) = (page.y, page.seek.found);
            if tab == Tab::Extensions {
                extension = extensions::found(app, &mut page);
            } else {
                draw_section(tab, app, &mut page, &self.view);
            }
            // the room around things that aren't there is none either
            if page.seek.found == found {
                page.y = before;
            }
        }
        let (found, go) = (page.seek.found, page.seek.go);
        if found == 0 && page.seek.is_on() {
            let words = crate::say!("Nothing here for “{query}”.", query = self.wanted.trim());
            page.y = page.ui.paragraph(&words, page.x, page.y + 6.0, page.w, 14.0, SOFT) + 6.0;
        }
        let foot = page.y;
        scroll.end(ui, view, foot + 16.0);
        self.found = scroll;
        if let Some(id) = extension {
            self.open_extension(Some(&id));
        } else if let Some(tab) = go {
            self.open(tab);
            self.turned = 0.25;
        }
    }

    /// The field above the sections.
    fn field(&mut self, ui: &mut Ui, rect: Rect) {
        let escapes = ui.types_in(SEEK) && crate::keys::pressed(KeyCode::Escape);
        ui.search_field(SEEK, rect, &mut self.wanted, say("Search"));
        if escapes {
            self.step_back();
        }

    }

    /// The sections down the side and the name of the one you are in. Gives
    /// what is left for the settings.
    fn list(&mut self, app: &mut App, ui: &mut Ui, rect: Rect, tab: &mut Tab) -> Rect {
        const ROWS: f32 = 114.0;
        let side = side(rect.w);
        let words = side >= LIST;
        // only its left corners are round
        ui_side(rect, side);
        draw_rectangle(rect.x + side - 1.0, rect.y + 1.0, 1.0, rect.h - 2.0, theme().line);
        if words {
            ui.text(say("Settings"), rect.x + 22.0, rect.y + 41.0, 20.0, Weight::Semi, 1.0);
            self.field(ui, Rect::new(rect.x + 14.0, rect.y + 62.0, side - 29.0, FIELD));
        }
        let seeking = self.is_seeking();
        let line = |i: f32| Rect::new(rect.x + 12.0, rect.y + if words { ROWS } else { 62.0 } + i * 38.0, side - 25.0, 36.0);
        let at = Tab::on(app.screen).position(|each| each == *tab).unwrap_or(0) as f32;
        let mark = towards(self.mark.unwrap_or(at), at, ui.step(), 22.0);
        self.mark = Some(mark);
        if !seeking {
            Shape::new(line(mark), 9.0).fill(theme().chosen);
        }
        for (i, each) in Tab::on(app.screen).enumerate() {
            let line = line(i as f32);
            let on = each == *tab && !seeking;
            let hover = ui.hover(line);
            if !on && hover > 0.0 {
                Shape::new(line, 9.0).fill(ui.ink(0.035 * hover));
            }
            let strength = if on { 1.0 } else { SOFT + (1.0 - SOFT) * hover };
            draw_icon(each.icon(), line.x + if words { 18.0 } else { line.w / 2.0 }, line.y + 18.0, 18.0, ui.ink(strength));
            if words {
                ui.text(each.name(), line.x + 37.0, line.y + 23.0, 14.0, if on { Weight::Semi } else { Weight::Medium }, strength);
            }
            if ui.clicked(line) {
                *tab = each;
                self.wanted.clear();
            }
        }
        let right = Rect::new(rect.x + side, rect.y, rect.w - side, rect.h);
        ui.text(if seeking { say("Found") } else { tab.name() }, right.x + 28.0, rect.y + 41.0, 20.0, Weight::Semi, 1.0);
        if ui.icon(rect.x + rect.w - 32.0, rect.y + 34.0, Icon::Close) {
            self.close();
        }
        if app.screen == Screen::Player && ui.icon(rect.x + rect.w - 70.0, rect.y + 34.0, if app.is_playing() { Icon::Pause } else { Icon::Play }) {
            // to hear what you change
            app.toggle_play();
        }
        let mut top = 62.0;
        if !words {
            // the list has no room for it
            self.field(ui, Rect::new(right.x + 24.0, rect.y + top, right.w - 48.0, FIELD));
            top += FIELD + 10.0;
        }
        if let (Tab::Look, Some(preview), false) = (*tab, &self.preview, seeking) {
            let place = Rect::new(right.x + 28.0, rect.y + top, self.preview_width(rect), PREVIEW.min(rect.h * 0.36));
            // the whole width of it, and as much of its lower part as fits
            let (w, h) = (preview.target.texture.width(), preview.target.texture.height());
            let part = h * place.h / PREVIEW;
            let source = Some(Rect::new(0.0, 0.0, w, part));
            gl_use_material(&preview.copying);
            draw_texture_ex(&preview.target.texture, place.x, place.y, WHITE, DrawTextureParams { dest_size: Some(vec2(place.w, place.h)), source, flip_y: true, ..Default::default() });
            gl_use_default_material();
            round_off(place, 14.0, theme().page);
            Shape::new(place, 14.0).outline(1.0, theme().edge);
            top += place.h + 10.0;
        }
        Rect::new(right.x, rect.y + top, right.w - 1.0, rect.h - top - 12.0)
    }
}

/// Everything in a section. Gives the page of the extensions to go to, if one
/// was asked for.
fn draw_section(tab: Tab, app: &mut App, page: &mut Page, view: &View) -> Option<View> {
    match tab {
        Tab::General => general::general(app, page),
        Tab::Practice => practice(app, page),
        Tab::Look => look(app, page),
        Tab::Sound => sound(app, page),
        Tab::Keyboard => keyboard(app, page),
        Tab::Shortcuts => general::shortcuts(app, page),
        Tab::Extensions => return extensions::draw(app, page, view),
        Tab::Data => general::data(app, page),
        Tab::About => general::about(app, page),
    }
    None
}

fn side(w: f32) -> f32 {
    if w < 700.0 { 60.0 } else { LIST }
}

fn ui_side(rect: Rect, side: f32) {
    let r = Rect::new(rect.x + 1.0, rect.y + 1.0, side, rect.h - 2.0);
    Shape::new(r, 19.0).fill(theme().side);
    draw_rectangle(r.x + r.w - 20.0, r.y, 19.0, r.h, theme().side);
}

// ---- how a page is laid out ----

/// Settings one under the other. Where there is room each has its name at the
/// left and its control at the right; otherwise the control goes beneath.
struct Page<'a> {
    ui: &'a mut Ui,
    x: f32,
    y: f32,
    w: f32,
    /// what is looked for, if only that is to be here
    seek: Seek,
    /// what has just come, how strong the ring around it is, and where it was drawn
    new: Option<(String, f32)>,
    new_at: Option<Rect>,
}

impl<'a> Page<'a> {
    fn new(ui: &'a mut Ui, x: f32, y: f32, w: f32) -> Self {
        Page { ui, x, y, w, seek: Seek::default(), new: None, new_at: None }
    }

    /// This was drawn just now, in a shape with such corners. If it is what has
    /// just come, that shows
    fn mark(&mut self, id: &str, row: Rect, radius: f32) {
        if let Some((_, strength)) = self.new.as_ref().filter(|(new, _)| new == id) {
            Shape::new(Rect::new(row.x - 3.0, row.y - 3.0, row.w + 6.0, row.h + 6.0), radius + 3.0).outline(2.0, self.ui.ink(*strength));
            self.new_at = Some(row);
        }
    }

    fn wide(&self) -> bool {
        self.w >= 480.0
    }

    /// Is something with these words here now? Everything is, until something
    /// is looked for; then it comes with the names of its section and its group.
    fn finds(&mut self, what: &[&str]) -> bool {
        if !self.seek.is_on() {
            return true;
        }
        let first = self.seek.found == 0;
        let Some(names) = self.seek.look(what) else { return false };
        if let Some(section) = names.section {
            if !first {
                self.y += 8.0;
                draw_rectangle(self.x, self.y.round(), self.w, 1.0, theme().line);
                self.y += 10.0;
            }
            // the way to the whole of it
            let wide = self.ui.fonts.width(section.name(), 15.0, Weight::Semi) + 52.0;
            let line = Rect::new(self.x - 8.0, self.y, wide + 8.0, 34.0);
            let hover = self.ui.hover(line);
            Shape::new(line, 9.0).fill(self.ui.ink(0.05 * hover));
            draw_icon(section.icon(), self.x + 9.0, self.y + 17.0, 18.0, self.ui.ink(1.0));
            self.ui.text(section.name(), self.x + 27.0, self.y + 22.5, 15.0, Weight::Semi, 1.0);
            draw_icon(Icon::Forth, self.x + wide - 14.0, self.y + 17.0, 12.0, self.ui.ink(SOFT + (1.0 - SOFT) * hover));
            if self.ui.clicked(line) {
                self.seek.go = Some(section);
            }
            self.y += 42.0;
        }
        if let Some(heading) = names.heading {
            self.ui.text(&heading, self.x, self.y + 13.0, 13.0, Weight::Medium, SOFT);
            self.y += 26.0;
        }
        true
    }

    /// a group of settings begins
    fn heading(&mut self, text: &str) {
        if self.seek.is_on() {
            return self.seek.under(text);
        }
        self.y += 10.0;
        self.ui.text(text, self.x, self.y + 14.0, 15.0, Weight::Semi, 1.0);
        self.y += 32.0;
    }

    fn rule(&mut self) {
        if self.seek.is_on() {
            // what comes next has nothing to do with the heading before
            return self.seek.under("");
        }
        self.y += 6.0;
        draw_rectangle(self.x, self.y.round(), self.w, 1.0, theme().line);
        self.y += 12.0;
    }

    /// a remark on what comes right before it
    fn note(&mut self, text: &str) {
        if !self.seek.is_on() || self.seek.near {
            self.y = self.ui.paragraph(text, self.x, self.y - 4.0, self.w, 13.0, SOFT) + 10.0;
        }
    }

    /// something worth knowing by itself, which can be looked for
    fn fact(&mut self, text: &str) {
        if self.finds(&[text]) {
            self.note(text);
        }
    }

    /// Name a setting and make room for its control, `h` tall
    fn place(&mut self, label: &str, hint: &str, h: f32) -> Rect {
        let control = if self.wide() { (self.w * 0.54).round() } else { self.w };
        if self.wide() {
            let rect = Rect::new(self.x + self.w - control, self.y, control, h);
            let room = self.w - control - 24.0;
            let label = self.ui.fonts.fit(label, 14.0, Weight::Regular, room);
            self.ui.text(&label, self.x, self.y + 24.0, 14.0, Weight::Regular, 1.0);
            let foot = if hint.is_empty() { 0.0 } else { self.ui.paragraph(hint, self.x, self.y + 30.0, room, 13.0, SOFT) - self.y };
            self.y += h.max(foot) + 16.0;
            return rect;
        }
        let label = self.ui.fonts.fit(label, 14.0, Weight::Regular, self.w);
        self.ui.text(&label, self.x, self.y + 14.0, 14.0, Weight::Regular, 1.0);
        let rect = Rect::new(self.x, self.y + 24.0, self.w, h);
        self.y += 24.0 + h + 8.0;
        if !hint.is_empty() {
            self.y = self.ui.paragraph(hint, self.x, self.y - 2.0, self.w, 13.0, SOFT);
        }
        self.y += 10.0;
        rect
    }

    /// one of up to four, side by side; true if the choice changed
    fn pick<T: Copy + PartialEq>(&mut self, label: &str, hint: &str, options: &[(T, &str)], value: &mut T) -> bool {
        let names: Vec<&str> = options.iter().map(|o| o.1).collect();
        if !self.finds(&[&[label, hint], &names[..]].concat()) {
            return false;
        }
        let current = options.iter().position(|o| o.0 == *value).unwrap_or(usize::MAX);
        let rect = self.place(label, hint, 38.0);
        let chosen = self.ui.segments(rect, &names, current);
        if let Some(i) = chosen {
            *value = options[i].0;
        }
        chosen.is_some()
    }

    /// `value` is 0..1 and `words` what it means
    fn slider(&mut self, id: &'static str, label: &str, value: f32, words: &str) -> Option<f32> {
        if !self.finds(&[label]) {
            return None;
        }
        if self.wide() {
            let rect = self.place(label, "", 38.0);
            let words = self.ui.fonts.fit(words, 14.0, Weight::Regular, rect.w - 92.0);
            let width = self.ui.fonts.width(&words, 14.0, Weight::Regular);
            self.ui.text_right(&words, rect.x + rect.w, rect.y + 24.0, 14.0, Weight::Regular, SOFT);
            return self.ui.slider(id, rect.x, rect.y + 19.0, rect.w - (width + 12.0).max(58.0), value);
        }
        let width = self.ui.fonts.width(words, 14.0, Weight::Regular);
        let label = self.ui.fonts.fit(label, 14.0, Weight::Regular, (self.w - width - 16.0).max(0.0));
        self.ui.text(&label, self.x, self.y + 14.0, 14.0, Weight::Regular, 1.0);
        self.ui.text_right(words, self.x + self.w, self.y + 14.0, 14.0, Weight::Regular, SOFT);
        self.y += 56.0;
        self.ui.slider(id, self.x, self.y - 22.0, self.w, value)
    }

    /// A number that goes up and down by one, with `words` for what it is now
    fn stepper(&mut self, label: &str, hint: &str, words: &str, value: i32, range: std::ops::RangeInclusive<i32>) -> Option<i32> {
        if !self.finds(&[label, hint]) {
            return None;
        }
        let rect = self.place(label, hint, 38.0);
        let shape = Shape::new(rect, 10.0);
        shape.fill(theme().page);
        shape.outline(1.0, theme().edge);
        let words = self.ui.fonts.fit(words, 14.0, Weight::Medium, (rect.w - 96.0).max(0.0));
        self.ui.centred(&words, rect.x + rect.w / 2.0, rect.y + 19.0, 14.0, Weight::Medium, 1.0);
        let mut to = None;
        for (x, sign, by) in [(rect.x, "−", -1), (rect.x + rect.w - 44.0, "+", 1)] {
            let place = Rect::new(x, rect.y, 44.0, 38.0);
            let can = range.contains(&(value + by));
            let strength = if can { SOFT + (1.0 - SOFT) * self.ui.hover(place) } else { 0.2 };
            // both signs drawn alike: letters of a font stand at different heights
            let (cx, cy) = (place.x + 22.0, place.y + 19.0);
            draw_rectangle((cx - 5.0).round(), cy - 0.75, 10.0, 1.5, self.ui.ink(strength));
            if sign == "+" {
                draw_rectangle(cx - 0.75, (cy - 5.0).round(), 1.5, 10.0, self.ui.ink(strength));
            }
            if can && self.ui.clicked(place) {
                to = Some(value + by);
            }
        }
        to
    }

    /// true if it was flipped, which it already is then
    fn switch(&mut self, label: &str, hint: &str, on: &mut bool) -> bool {
        if !self.finds(&[label, hint]) {
            return false;
        }
        let row = Rect::new(self.x, self.y, self.w, 38.0);
        let flipped = self.ui.switch(row, label, *on);
        *on ^= flipped;
        self.y += 38.0;
        if !hint.is_empty() {
            self.y = self.ui.paragraph(hint, self.x, self.y - 6.0, self.w - 60.0, 13.0, SOFT) + 2.0;
        }
        self.y += 4.0;
        flipped
    }

    /// buttons as wide as their words, on as many lines as they need
    fn buttons(&mut self, buttons: &[(Option<Icon>, &str)]) -> Option<usize> {
        if !self.finds(&buttons.iter().map(|b| b.1).collect::<Vec<_>>()) {
            return None;
        }
        let (mut x, mut pressed) = (self.x, None);
        for (i, (icon, label)) in buttons.iter().enumerate() {
            let w = self.ui.button_width(*icon, label).min(self.w);
            if x > self.x && x + w > self.x + self.w {
                (x, self.y) = (self.x, self.y + 46.0);
            }
            if self.ui.button(Rect::new(x, self.y, w, 38.0), *icon, label, Face::Plain) {
                pressed = Some(i);
            }
            x += w + 8.0;
        }
        self.y += 54.0;
        pressed
    }
}

// ---- practice ----

fn practice(app: &mut App, page: &mut Page) {
    let mut changed = false;
    let hint = match app.settings.practice_mode {
        PracticeMode::Watch => say("The music plays by itself."),
        PracticeMode::Melody => say("The music waits until you play the right notes."),
        PracticeMode::Rhythm => say("Play along. Your notes and timing are graded."),
        PracticeMode::Recital => say("The whole piece at full speed, graded more strictly."),
    };
    let modes = [(PracticeMode::Watch, say("Watch")), (PracticeMode::Melody, say("Melody")), (PracticeMode::Rhythm, say("Rhythm")), (PracticeMode::Recital, say("Recital"))];
    if page.pick(say("How to practise"), hint, &modes, &mut app.settings.practice_mode) {
        if app.settings.practice_mode == PracticeMode::Recital {
            app.settings.tempo = 1.0;
        }
        app.apply_practice_setup();
        changed = true;
    }
    if page.pick(say("You play"), "", &[(HandChoice::Both, say("Both hands")), (HandChoice::Left, say("Left")), (HandChoice::Right, say("Right"))], &mut app.settings.hand_choice) {
        app.apply_practice_setup();
        changed = true;
    }
    let tempo = app.settings.tempo;
    if let Some(v) = page.slider("tempo", say("Speed"), (tempo - 0.25) / 1.25, &crate::i18n::percent(tempo * 100.0)) {
        // full speed is easy to land on
        let percent = ((25.0 + v * 125.0) / 5.0).round() * 5.0;
        app.settings.tempo = percent / 100.0;
        app.speed_changed();
        changed = true;
    }
    if app.screen == Screen::Player {
        key(app, page);
    }

    page.rule();
    page.heading(say("Loop"));
    let looped = app.looped_bars().filter(|_| app.screen == Screen::Player);
    if app.screen == Screen::Player {
        let words = match looped {
            Some((a, b)) if a == b => crate::say!("Bar {bar} goes round and round.", bar = a + 1),
            Some((a, b)) => crate::say!("Bars {first} to {last} go round and round.", first = a + 1, last = b + 1),
            // one line, like the bars: the buttons mustn't move as you press them
            None if app.settings.sheet_music => say("Drag over bars in the sheet music, or use these.").into(),
            None => say("Repeat a passage until it sits.").into(),
        };
        page.fact(&words);
        let buttons = [(None, say("Start here")), (None, say("End here")), (None, say("Clear"))];
        if let Some(i) = page.buttons(&buttons[..if looped.is_some() { 3 } else { 2 }]) {
            loop_here(app, i);
        }
    } else {
        page.fact(say("Open a piece to choose the bars that repeat."));
    }
    let hint = say("Each time round that goes well is 5% faster, up to the speed you chose above.");
    if page.switch(say("Begin slowly and speed up"), hint, &mut app.settings.trainer) {
        app.set_up_trainer(true);
        changed = true;
    }
    if app.settings.trainer {
        let from = app.settings.trainer_from;
        if let Some(v) = page.slider("trainer", say("Begin at"), (from - 0.3) / 0.65, &crate::i18n::percent(from * 100.0)) {
            app.settings.trainer_from = ((30.0 + v * 65.0) / 5.0).round() * 5.0 / 100.0;
            app.set_up_trainer(true);
            changed = true;
        }
        if let Some(trainer) = app.trainer {
            page.note(&if trainer.there() { say("This loop is up to speed.").to_string() } else { crate::say!("This loop goes at {speed}% now.", speed = crate::i18n::fixed(trainer.speed * 100.0, 0)) });
        }
    }
    if page.pick(say("Start over after this many mistakes"), "", &[(0, say("Never")), (3, "3"), (5, "5"), (10, "10")], &mut app.settings.max_loop_errors) {
        app.practice.max_loop_errors = app.settings.max_loop_errors;
        changed = true;
    }
    if app.screen == Screen::Player {
        page.rule();
        bookmarks(app, page);
    }
    page.rule();
    timing(app, page);
    app.unsaved |= changed;
}

/// what is allowed for between a key and the app hearing of it
fn timing(app: &mut App, page: &mut Page) {
    page.heading(say("Timing"));
    let late = app.settings.key_delay;
    if let Some(v) = page.slider("key-delay", say("My keys arrive"), (late + 0.1) / 0.4, &lateness(late)) {
        // on time is easy to find again
        let to = v * 0.4 - 0.1;
        app.allow_for(if to.abs() < 0.008 { 0.0 } else { to });
    }
    page.note(say("Wireless headphones and some keyboards take a moment. Rhythm, Recital and your recordings allow for this much."));
    // a hundredth of a second here or there is only human
    if let Some(lean) = app.leaning.filter(|lean| (lean - late).abs() >= 0.015) {
        let ms = (lean * 200.0).round() as i32 * 5;
        let words = if ms == 0 { say("on time").into() } else { lateness(lean) };
        page.fact(&crate::say!("In your last pass they came {lateness}.", lateness = words));
        if page.buttons(&[(None, say("Allow for that"))]).is_some() {
            app.allow_for(lean.clamp(-0.1, 0.3));
        }
    }
}

/// so many thousandths of a second, in words
fn lateness(late: f32) -> String {
    match (late * 200.0).round() as i32 * 5 {
        0 => say("On time").into(),
        ms if ms > 0 => crate::say!("{ms} ms late", ms = ms),
        ms => crate::say!("{ms} ms early", ms = -ms),
    }
}

/// how much higher or lower than written the piece is played
fn key(app: &mut App, page: &mut Page) {
    let by = app.transposed() as i32;
    let words = match by {
        0 => say("As written").to_string(),
        12 => say("An octave higher").to_string(),
        -12 => say("An octave lower").to_string(),
        n if n > 0 => crate::say!("{n} half steps higher", n = n),
        n => crate::say!("{n} half steps lower", n = n.abs()),
    };
    let mut to = page.stepper(crate::say_ctx!("transpose", "Key"), "", &words, by, -12..=12);
    let easiest = app.song.score.easiest_shift(by as i8) as i32;
    let mut buttons = Vec::new();
    let mut targets = Vec::new();
    if easiest != by {
        buttons.push((None, say("Fewest black keys")));
        targets.push(easiest);
    }
    if by != 0 {
        buttons.push((None, say("As written")));
        targets.push(0);
    }
    if !buttons.is_empty() {
        if let Some(i) = page.buttons(&buttons) {
            to = Some(targets[i]);
        }
    }
    if let Some(to) = to {
        let piece = app.song.piece_id.clone();
        if let Err(why) = app.transpose(&piece, to as i8) {
            app.say(why);
        }
    }
}

fn bookmarks(app: &mut App, page: &mut Page) {
    page.heading(say("Bookmarks"));
    let id = app.song.piece_id.clone();
    let marks = app.library.piece(&id).map(|p| p.bookmarks.clone()).unwrap_or_default();
    let (x, w) = (page.x, page.w);
    for mark in marks {
        if !page.finds(&[]) {
            continue;
        }
        let row = Rect::new(x - 12.0, page.y - 6.0, w + 24.0, 40.0);
        let ui = &mut *page.ui;
        let hover = ui.hover(row);
        if hover > 0.0 {
            Shape::new(row, 10.0).fill(fade(theme().panel, hover));
        }
        let line = row.y + 25.0;
        ui.text(&fmt_duration(mark), x, line, 14.0, Weight::Medium, 1.0);
        ui.text(&crate::say!("Bar {bar}", bar = app.sheet.eng.measure_at(mark) + 1), x + 58.0, line, 14.0, Weight::Regular, SOFT);
        if ui.icon(x + w - 9.0, row.y + 20.0, Icon::Close) {
            app.library.remove_bookmark(&id, mark);
            app.library.save();
        } else if ui.clicked(row) {
            app.seek(mark);
        }
        page.y += 42.0;
    }
    if page.buttons(&[(Some(Icon::Plus), say("Mark this moment"))]).is_some() {
        app.library.add_bookmark(&id, app.position());
        app.library.save();
    }
}

/// Start the loop where the music is (0), end it there (1), or clear it (2)
pub fn loop_here(app: &mut App, button: usize) {
    // on the line between two bars, one starts and the other ends
    let here = app.position();
    let bar = app.sheet.eng.measure_at(if button == 0 { here + 0.05 } else { here - 0.05 });
    app.loop_bars(new_loop(button, app.looped_bars(), bar, app.sheet.eng.bars));
}

/// The bars to loop after pressing Start here (0), End here (1) or Clear (2),
/// counted from 0 and both included. Either end can be set first; the other
/// then sits a few bars away.
fn new_loop(button: usize, now: Option<(usize, usize)>, here: usize, bars: usize) -> Option<(usize, usize)> {
    const USUAL: usize = 4;
    let here = here.min(bars - 1);
    match button {
        0 => Some((here, now.map(|r| r.1).filter(|end| *end >= here).unwrap_or(here + USUAL - 1).min(bars - 1))),
        1 => Some((now.map(|r| r.0).filter(|start| *start <= here).unwrap_or((here + 1).saturating_sub(USUAL)), here)),
        _ => None,
    }
}

// ---- the look ----

fn look(app: &mut App, page: &mut Page) {
    page.heading(say("Theme"));
    themes(app, page);
    page.rule();
    let mut changed = page.switch(say("Sheet music"), say("The page above the falling notes."), &mut app.settings.sheet_music);

    page.rule();
    page.heading(say("Falling notes"));
    let look = &mut app.settings;
    changed |= page.pick(say("Shape"), "", &[(NoteShape::Slanted, say("Slanted")), (NoteShape::Straight, say("Straight"))], &mut look.note_shape);
    changed |= page.pick(say("Finish"), "", &[(NoteStyle::Solid, say("Solid")), (NoteStyle::Shaded, say("Shaded")), (NoteStyle::Glass, say("Glass"))], &mut look.note_style);
    changed |= hand_colours(app, page);
    let look = &mut app.settings;
    changed |= written(page, say("Written on the notes"), &with_chosen(LabelKind::note_choices(), look.note_labels), &mut look.note_labels);
    if look.note_labels == LabelKind::FingerHints || page.seek.is_on() {
        let bare = app.song.score.notes.iter().filter(|n| n.finger.is_none()).count();
        let beyond = app.song.score.notes.iter().zip(&app.song.fingers).any(|(n, f)| n.finger.is_none() && *f == 0);
        let words = match (bare, look.suggest_fingers) {
            _ if app.screen != Screen::Player => say("They fit most hands. What a file says comes first."),
            (0, _) => say("This file has all of its own fingering."),
            (_, true) if beyond => say("Not all of this can be played by two hands, and those notes get no finger."),
            (n, true) if n == app.song.score.notes.len() => say("This file has no fingering in it, so these are suggestions. They fit most hands, not every one."),
            (n, false) if n == app.song.score.notes.len() => say("This file has no fingering in it."),
            _ => say("This file has some fingering of its own, which comes first."),
        };
        changed |= page.switch(say("Suggest fingers"), words, &mut look.suggest_fingers);
    }
    // as easy to double as to halve, with the usual speed in the middle
    if let Some(v) = page.slider("note-speed", say("How fast they fall"), look.note_speed.log2() / 2.0 + 0.5, &crate::i18n::percent(look.note_speed * 100.0)) {
        let percent = (2f32.powf((v - 0.5) * 2.0) * 10.0).round() * 10.0;
        look.note_speed = (percent / 100.0).clamp(0.5, 2.0);
        changed = true;
    }
    changed |= page.switch(say("Paler when quiet"), say("Loud notes stand out from soft ones."), &mut look.show_loudness);
    changed |= page.switch(say("Lines between the bars"), "", &mut look.bar_lines);
    changed |= page.switch(say("Lines between the octaves"), say("The upright ones, from the keys to the top."), &mut look.octave_lines);
    let effects = [(NoteEffect::None, say("None")), (NoteEffect::Ripples, say("Ripples")), (NoteEffect::Petals, say("Petals")), (NoteEffect::Dust, say("Dust"))];
    changed |= page.pick(say("When a note is played"), "", &effects, &mut look.note_effect);

    page.rule();
    page.heading(say("Wallpaper"));
    wallpapers(app, page);
    let plain = app.settings.wallpaper_id == PAPER;
    let look = &mut app.settings;
    if !plain {
        changed |= page.pick(say("Shading"), "", &[(Shading::Even, say("Even")), (Shading::Fade, say("Fade")), (Shading::Edges, say("Edges"))], &mut look.shading);
        if let Some(v) = page.slider("darken", say("Darkness"), look.darken / 0.8, &crate::i18n::percent(look.darken * 100.0)) {
            look.darken = (v * 80.0).round() / 100.0;
            changed = true;
        }
        let words = if look.blur > 0.0 { crate::i18n::fixed(look.blur * 24.0, 0) } else { say("None").into() };
        if let Some(v) = page.slider("blur", say("Blur"), look.blur, &words) {
            look.blur = (v * 24.0).round() / 24.0;
            changed = true;
        }
    }
    let airs = [(AirEffect::None, say("None")), (AirEffect::Mist, say("Mist")), (AirEffect::Rain, say("Rain")), (AirEffect::Snow, say("Snow"))];
    changed |= page.pick(say("In the air"), "", &airs, &mut look.air_effect);

    page.rule();
    page.heading(say("Piano keys"));
    let kinds: Vec<_> = with_chosen(LabelKind::key_choices(), look.key_labels).into_iter().map(|kind| (kind, kind.name())).collect();
    changed |= page.pick(say("Written on the keys"), "", &kinds, &mut look.key_labels);
    changed |= page.switch(say("Only the keys the piece needs"), say("There are fewer of them, and they are wider."), &mut look.fitted_keys);
    if changed {
        app.look_changed();
    }
}

/// what this language offers, and what was chosen in another one
fn with_chosen(mut kinds: Vec<LabelKind>, chosen: LabelKind) -> Vec<LabelKind> {
    if !kinds.contains(&chosen) {
        kinds.push(chosen);
    }
    kinds
}

/// which words to write, out of more than fit side by side
fn written(page: &mut Page, label: &str, kinds: &[LabelKind], value: &mut LabelKind) -> bool {
    let names: Vec<&str> = kinds.iter().map(|kind| kind.name()).collect();
    if !page.finds(&[&[label], &names[..]].concat()) {
        return false;
    }
    let current = kinds.iter().position(|kind| kind == value).unwrap_or(0);
    let rect = page.place(label, "", Ui::choices_height(kinds.len()));
    let chosen = page.ui.choices(rect.x, rect.y, rect.w, &names, current);
    if let Some(i) = chosen {
        *value = kinds[i];
    }
    chosen.is_some()
}

fn hand_colours(app: &mut App, page: &mut Page) -> bool {
    const STEP: f32 = 46.0;
    let ground = app.ground();
    let pairs = app.registry.color_pairs.clone();
    if !page.finds(&[&[say("Hand colours")], &pairs.iter().map(|p| p.display_name()).collect::<Vec<_>>()[..]].concat()) {
        return false;
    }
    let room = if page.wide() { (page.w * 0.54).round() } else { page.w };
    let columns = ((room + 8.0) / STEP) as usize;
    let name = pairs.iter().find(|p| p.id == app.settings.color_pair_id).map(|p| p.display_name().to_string()).unwrap_or_default();
    let rect = page.place(say("Hand colours"), &name, pairs.len().div_ceil(columns) as f32 * STEP - 6.0);
    let ui = &mut *page.ui;
    let mut changed = false;
    for (i, def) in pairs.iter().enumerate() {
        let (cx, cy) = (rect.x + 19.0 + (i % columns) as f32 * STEP, rect.y + 19.0 + (i / columns) as f32 * STEP);
        let shown = def.colours.on(ground);
        // one colour for both hands: the left is only an outline
        if shown.one_colour() {
            ring(cx, cy, 13.0, 1.5, ui.ink(1.0));
        } else {
            half_disc(cx, cy, 14.0, -1.0, shown.left);
        }
        half_disc(cx, cy, 14.0, 1.0, if shown.one_colour() { ui.ink(1.0) } else { shown.right });
        let around = Rect::new(cx - 19.0, cy - 19.0, 38.0, 38.0);
        let ringed = ui.glow(around, Lights::Playing, app.settings.color_pair_id == def.id).max(0.3 * ui.hover(around));
        if ringed > 0.0 {
            ring(cx, cy, 18.5, 1.5 + 0.5 * ringed, ui.ink(ringed));
        }
        if ui.clicked(around) {
            app.settings.color_pair_id = def.id.clone();
            changed = true;
        }
    }
    changed
}

/// pages that suit: light ones first, then dark ones
const PAGES: [&str; 8] = ["#ffffff", "#fbf6ec", "#f1f4f8", "#f0f4ec", "#fbf1f0", "#141416", "#10172a", "#0f1d18"];
const ACCENTS: [&str; 8] = ["#cdff0b", "#ffc02e", "#ff8f5c", "#ff7aa8", "#a78bfa", "#6cb6ff", "#4ade9e", "#9aa0a8"];

/// what the page and its controls are made of
fn themes(app: &mut App, page: &mut Page) {
    const GAP: f32 = 12.0;
    let all = app.themes();
    let names: Vec<&str> = all.iter().map(|t| t.name.as_str()).collect();
    if page.finds(&[&[say("Theme")], &names[..]].concat()) {
        let columns = if page.wide() { 5 } else { 4 };
        let w = (page.w - GAP * (columns - 1) as f32) / columns as f32;
        let (x, y) = (page.x, page.y + 2.0);
        for (i, each) in all.iter().enumerate() {
            let rect = Rect::new(x + (i % columns) as f32 * (w + GAP), y + (i / columns) as f32 * 88.0, w, 76.0);
            if theme_tile(page.ui, &each.looks, rect, &each.name, app.theme_id() == each.id) {
                app.choose_theme(&each.id);
            }
        }
        page.y += all.len().div_ceil(columns) as f32 * 88.0 + 6.0;
    }
    if let (Some(by), _) = app.panels.changed_by() {
        page.note(&crate::say!("{extension} changes the colours for now. Choose one here to have yours back.", extension = app.host.name(by)));
    }
    let Some(before) = app.own_colours().filter(|_| app.theme_id() == YOUR_THEME) else { return };
    let mut own = before.clone();
    // what was made for the old page may not be read on the new one
    if colour_row(page, say("Page"), say("Words follow by themselves, dark or light."), "own-page", &PAGES, &mut own.page) {
        own = Colours { page: own.page, accent: own.accent, ..Default::default() };
    }
    let mut accent = own.accent.clone().unwrap_or_else(|| hex(LIME));
    colour_row(page, say("Here and now"), say("The bar you are in, and the keys that sound."), "own-accent", &ACCENTS, &mut accent);
    own.accent = Some(accent);
    if let Err(why) = own.theme() {
        page.note(&crate::say!("Not used yet: {why}.", why = why));
    }
    if own != before {
        app.set_own_colours(own);
    }
}

/// some colours to pick from, and a field for any other
fn colour_row(page: &mut Page, label: &str, hint: &str, id: &str, some: &[&str], value: &mut String) -> bool {
    const STEP: f32 = 34.0;
    if !page.finds(&[label, hint]) {
        return false;
    }
    let room = if page.wide() { (page.w * 0.54).round() } else { page.w };
    let columns = ((room / STEP) as usize).clamp(1, some.len());
    let rows = some.len().div_ceil(columns) as f32;
    let rect = page.place(label, hint, rows * STEP + 48.0);
    let ui = &mut *page.ui;
    let before = value.clone();
    for (i, colour) in some.iter().enumerate() {
        let (cx, cy) = (rect.x + 14.0 + (i % columns) as f32 * STEP, rect.y + 16.0 + (i / columns) as f32 * STEP);
        disc(cx, cy, 10.5, hex_color(colour).unwrap_or(WHITE));
        ring(cx, cy, 11.0, 1.0, ui.ink(0.22));
        let around = Rect::new(cx - 16.0, cy - 16.0, 32.0, 32.0);
        let ringed = ui.glow(around, Lights::Playing, value.eq_ignore_ascii_case(colour)).max(0.3 * ui.hover(around));
        if ringed > 0.0 {
            ring(cx, cy, 14.5, 1.5 + 0.5 * ringed, ui.ink(ringed));
        }
        if ui.clicked(around) {
            *value = colour.to_string();
        }
    }
    ui.text_field(id, Rect::new(rect.x, rect.y + rows * STEP + 6.0, 124.0f32.min(rect.w), 38.0), value, "#0f0f10", None);
    value.truncate(value.char_indices().nth(9).map_or(value.len(), |(i, _)| i));
    *value != before
}

/// The app in small: its page, a card, two lines of words and the moment. With
/// two looks each has half of it, and with none it is empty.
fn theme_tile(ui: &mut Ui, looks: &[Theme], rect: Rect, name: &str, chosen: bool) -> bool {
    let face = Shape::new(Rect { h: rect.h - 24.0, ..rect }, 10.0);
    let r = face.rect;
    let Some(look) = looks.first() else {
        face.fill(theme().panel);
        draw_icon(Icon::Plus, r.x + r.w / 2.0, r.y + r.h / 2.0, 18.0, ui.ink(1.0));
        return chosen_tile(ui, rect, face, name, chosen);
    };
    let other = looks.last().unwrap_or(look);
    face.fill(other.page);
    if looks.len() > 1 {
        // round where the tile is, straight where the two meet
        let half = (r.w / 2.0).round();
        Shape::new(Rect { w: half, ..r }, 10.0).fill(look.page);
        draw_rectangle(r.x + half - 11.0, r.y, 11.0, r.h, look.page);
    }
    let x = r.x + 12.0;
    let words = |w: f32| if looks.len() > 1 { w.min(r.w / 2.0 - 16.0) } else { w };
    fill(x, r.y + 13.0, words(r.w * 0.42), 6.0, 3.0, look.ink);
    fill(x, r.y + 24.0, words(r.w * 0.3), 5.0, 2.5, look.idle);
    fill(x, r.y + 34.0, words(r.w * 0.36), 5.0, 2.5, look.idle);
    let last = r.x + r.w - 12.0;
    fill(last - 24.0, r.y + 13.0, 8.0, 26.0, 3.0, other.accent);
    fill(last - 11.0, r.y + 21.0, 8.0, 18.0, 3.0, other.ink);
    chosen_tile(ui, rect, face, name, chosen)
}

/// the frame of a tile and its name beneath; true if it was clicked
fn chosen_tile(ui: &mut Ui, rect: Rect, face: Shape, name: &str, chosen: bool) -> bool {
    let r = face.rect;
    let hover = ui.hover(rect);
    face.outline(1.0, ui.ink(0.14 + 0.26 * hover));
    let ringed = ui.glow(rect, Lights::Playing, chosen);
    if ringed > 0.0 {
        Shape::new(Rect::new(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0), 13.0).outline(2.0, ui.ink(ringed));
    }
    let name = ui.fonts.fit(name, 13.0, Weight::Regular, rect.w + 6.0);
    ui.centred(&name, rect.x + rect.w / 2.0, rect.y + rect.h - 7.0, 13.0, Weight::Regular, if chosen { 1.0 } else { SOFT });
    ui.clicked(rect)
}

/// what there is to see on Home and in the player's top row
fn parts(app: &mut App, page: &mut Page) {
    for (heading, home) in [(say("What Home shows"), true), (say("What the player shows"), false)] {
        page.rule();
        page.heading(heading);
        for part in PARTS.iter().filter(|p| p.home == home) {
            let mut shown = app.shows(part.id);
            if page.switch(part.label(), "", &mut shown) {
                app.show_part(part.id, shown);
            }
        }
    }
    let (_, hiding) = app.panels.changed_by();
    if !hiding.is_empty() {
        let names: Vec<&str> = hiding.iter().map(|by| app.host.name(by)).collect();
        page.note(&if names.len() == 1 { crate::say!("{extension} keeps some of these away for now. Switch them on here to have them back.", extension = names[0]) } else { crate::say!("{extensions} keep some of these away for now. Switch them on here to have them back.", extensions = crate::i18n::list(&names.iter().map(|name| name.to_string()).collect::<Vec<_>>())) });
    }
}

/// half of a circle, on the left (-1) or right (1) of its middle
fn half_disc(cx: f32, cy: f32, r: f32, side: f32, color: Color) {
    let mut vertices = vec![Vertex::new(cx, cy, 0.0, 0.0, 0.0, color)];
    for i in 0..=16 {
        let angle = (i as f32 / 16.0 - 0.5) * std::f32::consts::PI;
        vertices.push(Vertex::new(cx + side * r * angle.cos(), cy + r * angle.sin(), 0.0, 0.0, 0.0, color));
    }
    draw_mesh(&Mesh { vertices, indices: (1..=16).flat_map(|i| [0, i, i + 1]).collect(), texture: None });
}

/// a wallpaper in small, with its name beneath; `None` is the empty frame
/// waiting for your own picture
fn wallpaper_tile(app: &mut App, ui: &mut Ui, def: Option<&WallpaperDef>, rect: Rect, name: &str) -> bool {
    let face = Shape::new(Rect { h: rect.h - 24.0, ..rect }, 10.0);
    let chosen = def.is_some_and(|d| d.id == app.settings.wallpaper_id);
    match def.map(|def| app.wallpapers.small(def)) {
        Some(Some(paper)) => paper.paint(&face, WHITE),
        Some(None) => face.fill(theme().panel),
        None => {
            face.fill(theme().panel);
            draw_icon(Icon::Plus, face.rect.x + face.rect.w / 2.0, face.rect.y + face.rect.h / 2.0, 18.0, ui.ink(1.0));
        }
    }
    chosen_tile(ui, rect, face, name, chosen)
}

/// all the wallpapers and a place for your own
fn wallpapers(app: &mut App, page: &mut Page) {
    const GAP: f32 = 12.0;
    let columns = if page.wide() { 5 } else { 3 };
    let w = (page.w - GAP * (columns - 1) as f32) / columns as f32;
    let (x, y) = (page.x, page.y + 2.0);
    let place = |i: usize| Rect::new(x + (i % columns) as f32 * (w + GAP), y + (i / columns) as f32 * 88.0, w, 76.0);
    let defs = app.registry.wallpapers.clone();
    if !page.finds(&[&[say("Wallpaper"), say("Your picture")], &defs.iter().map(|d| d.display_name()).collect::<Vec<_>>()[..]].concat()) {
        return;
    }
    let mut choose = false;
    let mut count = defs.len();
    for (i, def) in defs.iter().enumerate() {
        if wallpaper_tile(app, page.ui, Some(def), place(i), def.display_name()) {
            // a second click on your own picture swaps it for another
            if def.id == YOUR_PICTURE && app.settings.wallpaper_id == def.id {
                choose = true;
            } else {
                app.choose_wallpaper(&def.id);
            }
        }
        page.mark(&def.id, Rect { h: 52.0, ..place(i) }, 10.0);
    }
    let has_own = defs.iter().any(|d| d.id == YOUR_PICTURE);
    if !has_own {
        choose |= wallpaper_tile(app, page.ui, None, place(count), say("Your picture"));
        count += 1;
    }
    page.y += count.div_ceil(columns) as f32 * 88.0 + 6.0;
    if has_own {
        choose |= page.buttons(&[(Some(Icon::Plus), say("Choose another picture"))]).is_some();
    }
    if choose {
        add_picture(app);
    }
}

/// a wallpaper of your own
pub fn add_picture(app: &mut App) {
    if let Some(path) = rfd::FileDialog::new().add_filter(say("Pictures"), &PICTURES).pick_file() {
        cards::take(app, vec![path]);
    }
}

// ---- the sound ----

fn sound(app: &mut App, page: &mut Page) {
    let mut changed = false;
    let volume = app.settings.volume;
    if let Some(v) = page.slider("volume", say("Volume"), volume, &crate::i18n::percent(volume * 100.0)) {
        app.settings.volume = (v * 100.0).round() / 100.0;
        app.audio.set_volume(app.settings.volume);
        changed = true;
    }
    let tone = app.settings.tone;
    let words = crate::i18n::signed_percent(tone * 100.0);
    if let Some(v) = page.slider("tone", say("Tone, warm to bright"), (tone + 1.0) / 2.0, &words) {
        // it is easy to find the middle again
        let v = v * 2.0 - 1.0;
        app.settings.tone = if v.abs() < 0.07 { 0.0 } else { (v * 100.0).round() / 100.0 };
        changed = true;
    }
    // beside the music it is about the piece there, on Home about all of them
    let here = app.screen == Screen::Player;
    let quiet = match Lift::of(&app.song.score).lifts() {
        _ if !here => say("Some files are written very softly. This way they are played as loud as others, and the files stay as they are.").into(),
        true => crate::say!("“{title}” is written very softly. This way it is played as loud as other pieces, and its file stays as it is.", title = app.shown_title()),
        false => crate::say!("“{title}” is loud enough as it is written.", title = app.shown_title()),
    };
    if page.switch(say("Play quiet pieces louder"), &quiet, &mut app.settings.lift_quiet) {
        app.apply_practice_setup();
        changed = true;
    }
    page.rule();
    changed |= cover(app, page);
    page.rule();
    outside(app, page);
    page.rule();
    page.heading(say("Piano"));
    sounds(app, page);
    page.rule();
    page.heading(say("Reverb"));
    let asks = if here { app.song.score.asks } else { Default::default() };
    let wants = match (asks.room, asks.reverb) {
        _ if !here => say("Some files ask for a room and a reverb of their own.").into(),
        (None, None) => crate::say!("“{title}” asks for nothing itself, so what you choose here is heard.", title = app.shown_title()),
        (Some(Room::None), _) => crate::say!("“{title}” asks for none.", title = app.shown_title()),
        (Some(room), None) => crate::say!("“{title}” asks for a {room}.", title = app.shown_title(), room = room.in_sentence()),
        (None, Some(level)) => crate::say!("“{title}” asks for {amount}%.", title = app.shown_title(), amount = crate::i18n::fixed(level * 100.0, 0)),
        (Some(room), Some(level)) => crate::say!("“{title}” asks for a {room}, {amount}%.", title = app.shown_title(), room = room.in_sentence(), amount = crate::i18n::fixed(level * 100.0, 0)),
    };
    changed |= page.switch(say("As the piece asks"), &wants, &mut app.settings.piece_reverb);
    // to touch these is to choose for yourself
    let (mut room, amount) = app.settings.reverb_for(&asks);
    if page.pick(say("The piano stands in"), "", &Room::ALL.map(|room| (room, room.name())), &mut room) {
        app.settings.choose_reverb(&asks, room, amount);
        changed = true;
    }
    if room != Room::None {
        if let Some(v) = page.slider("reverb", say("How much you hear of it"), amount, &crate::i18n::percent(amount * 100.0)) {
            app.settings.choose_reverb(&asks, room, (v * 100.0).round() / 100.0);
            changed = true;
        }
    }
    page.rule();
    page.heading(say("Pedals"));
    let pedalled = app.song.score.notes.iter().any(|n| n.soft || n.s > n.d + 0.01);
    let pedals = if !here { say("They hold and soften its notes, if it has any written in it.").into() } else if pedalled { say("They hold and soften its notes. Without them a note stops with its key.").into() } else { crate::say!("“{title}” has none written in it.", title = app.shown_title()) };
    if page.switch(say("The pedals in the piece"), &pedals, &mut app.settings.piece_pedal) {
        app.apply_practice_setup();
        changed = true;
    }
    changed |= page.switch(say("My pedal is the wrong way round"), say("For one that holds the notes while your foot is off it."), &mut app.settings.contrary_pedal);
    page.fact(say("All three pedals of a MIDI piano work. On the typing keys, hold Tab for the sustain pedal."));
    page.rule();
    page.heading(say("Keeping time"));
    if page.switch(say("Metronome"), "", &mut app.settings.metronome) {
        app.set_metronome(app.settings.metronome);
    }
    if page.switch(say("Count a bar in before the music"), "", &mut app.settings.count_in) {
        app.apply_loop();
        changed = true;
    }
    page.rule();
    page.heading(say("Hands you hear"));
    changed |= page.switch(say("Left hand"), "", &mut app.settings.left_hand);
    changed |= page.switch(say("Right hand"), "", &mut app.settings.right_hand);
    page.note(say("A hand that is off is silent, and its notes turn faint."));
    page.rule();
    changed |= finer(app, page);
    app.unsaved |= changed;
}

/// a share, and how it is written
fn share(page: &mut Page, id: &'static str, label: &str, value: &mut f32) -> bool {
    let to = page.slider(id, label, *value, &crate::i18n::percent(*value * 100.0)).map(|v| (v * 100.0).round() / 100.0);
    let moved = to.is_some_and(|to| to != *value);
    *value = to.unwrap_or(*value);
    moved
}

/// How a person would play what is written. True if any of it was changed.
fn cover(app: &mut App, page: &mut Page) -> bool {
    page.heading(say("Cover mode"));
    let mut changed = page.switch(say("Play it like a person would"), say("The tune stands out, phrases rise and fall, and the pedal joins in. The files stay as they are."), &mut app.settings.cover);
    if app.settings.cover {
        let set = &mut app.settings;
        changed |= share(page, "cover-melody", say("Bring out the tune"), &mut set.cover_melody);
        changed |= share(page, "cover-phrasing", say("Rise and fall"), &mut set.cover_phrasing);
        changed |= share(page, "cover-timing", say("Give and take in time"), &mut set.cover_timing);
        changed |= share(page, "cover-pedal", say("Pedal where none is written"), &mut set.cover_pedal);
        let title = app.shown_title();
        let leaves = Leaves::of(&app.song.score);
        let here = match (leaves.nothing(), leaves.touch == 0.0 && leaves.timing == 0.0, leaves.pedal) {
            _ if app.screen != Screen::Player => say("What somebody played already stays the way they played it.").into(),
            (true, ..) => crate::say!("Somebody played “{title}” already, pedal and all, so it stays as it is.", title = title),
            (_, true, _) => crate::say!("Somebody played “{title}” already, so only the pedal is new.", title = title),
            (.., false) => crate::say!("“{title}” has a pedal of its own and keeps it.", title = title),
            _ => String::new(),
        };
        let exact = say("While you practise or record, and with the metronome on, every note comes exactly on time.");
        let words = match crate::i18n::current() {
            crate::i18n::Language::Japanese => format!("{here}{exact}"),
            crate::i18n::Language::English | crate::i18n::Language::Pseudo => format!("{here} {exact}"),
        };
        page.note(words.trim_start());
    }
    if changed {
        app.manner_changed();
    }
    changed
}

/// What few people look for. True if any of it was changed.
fn finer(app: &mut App, page: &mut Page) -> bool {
    page.heading(say("Advanced"));
    let half = page.switch(say("Follow a half-pressed pedal"), say("Where a piece says how deep the pedal is, its notes fade sooner the higher it comes."), &mut app.settings.half_pedal);
    let set = &mut app.settings;
    let mut changed = half | share(page, "strings", say("Strings that ring along"), &mut set.strings);
    page.note(say("With the pedal down, the other strings of a piano hum quietly with the ones you play."));
    changed |= share(page, "felt", say("Soft pedal makes notes rounder"), &mut set.soft_felt);
    page.note(say("At 0% it only makes them quieter."));
    let pause = set.echo_pause;
    let words = crate::say!("{ms} ms", ms = crate::i18n::fixed(pause * 1000.0, 0));
    if let Some(v) = page.slider("echo-pause", say("Pause before the reverb"), pause / Answer::LONGEST, &words) {
        set.echo_pause = (v * Answer::LONGEST * 1000.0).round() / 1000.0;
        changed = true;
    }
    changed |= share(page, "echo-width", say("Width of the reverb"), &mut set.echo_width);
    changed |= share(page, "echo-bass", say("Bass taken out of the reverb"), &mut set.echo_bass);
    let mut reset = false;
    if set.finer() != Settings::default().finer() && page.buttons(&[(Some(Icon::Undo), say("Set these back"))]).is_some() {
        set.set_finer(Settings::default().finer());
        reset = true;
    }
    if half || reset {
        app.manner_changed();
    }
    changed || reset
}

/// the piano sounds there are, and a way to add your own
fn sounds(app: &mut App, page: &mut Page) {
    for sound in app.registry.sounds.clone() {
        let chosen = sound.id == app.settings.sound_id;
        let yours = sound.origin == "user";
        let from = app.extensions.iter().find(|e| e.id == sound.origin).map(|e| e.name.clone());
        let credit = piano_of(&sound).map(Piano::credit).unwrap_or_default();
        if !page.finds(&[sound.display_name(), &credit]) {
            continue;
        }
        let keep = if yours { 34.0 } else { 0.0 };
        let row = Rect::new(page.x, page.y, page.w, row_height(page, &credit, keep));
        let bin = Rect::new(row.x + row.w - 42.0, row.y + row.h / 2.0 - 19.0, 38.0, 38.0);
        // taken first: it lies on the row
        let gone = yours && page.ui.clicked(bin);
        let state = match (chosen, app.sound_is_coming()) {
            (true, true) => say("Loading"),
            (true, false) => say("In use"),
            _ => "",
        };
        let said = from.filter(|_| state.is_empty()).unwrap_or(state.to_string());
        let pressed = tall_row(page, sound.display_name(), &credit, &said, chosen, keep);
        page.mark(&sound.id, row, 11.0);
        if yours {
            let hover = page.ui.hover(bin);
            draw_icon(Icon::Bin, bin.x + 19.0, bin.y + 19.0, 16.0, page.ui.ink(SOFT + (1.0 - SOFT) * hover));
        }
        if gone {
            app.remove_sound(&sound.id);
        } else if pressed && !chosen {
            app.settings.sound_id = sound.id;
            app.unsaved = true;
        }
    }
    if page.buttons(&[(Some(Icon::Plus), say("Add a SoundFont"))]).is_some() {
        add_sound(app);
    }
    page.y -= 4.0;
    page.note(say("Any .sf2 file with a piano in it. The app keeps a copy."));
    more_pianos(app, page);
}

/// a piano of your own
pub fn add_sound(app: &mut App) {
    if let Some(file) = rfd::FileDialog::new().add_filter(say("SoundFonts"), &["sf2"]).pick_file() {
        cards::take(app, vec![file]);
    }
}

/// pianos that others have recorded and given away, to download
fn more_pianos(app: &mut App, page: &mut Page) {
    let offers: Vec<&'static Piano> = app.pianos_to_get().collect();
    if offers.is_empty() {
        return;
    }
    page.rule();
    page.heading(say("More pianos"));
    page.note(say("Free, recorded by others and shared for everyone. Each is downloaded only if you want it."));
    for piano in &offers {
        if !page.finds(&[piano.display_name(), &piano.credit()]) {
            continue;
        }
        let row = Rect::new(page.x, page.y, page.w, row_height(page, &piano.credit(), 34.0));
        let button = Rect::new(row.x + row.w - 42.0, row.y + row.h / 2.0 - 19.0, 38.0, 38.0);
        let coming = app.downloading(piano).map(|d| d.progress());
        // taken first: it lies on the row
        let stop = coming.is_some() && page.ui.clicked(button);
        let said = match coming {
            None => piano.megabytes(),
            Some(Some(part)) => crate::i18n::percent((part * 100.0).floor()),
            Some(None) => say("Unpacking").into(),
        };
        let pressed = tall_row(page, piano.display_name(), &piano.credit(), &said, false, 34.0);
        let icon = if coming.is_some() { Icon::Close } else { Icon::Fetch };
        let hover = page.ui.hover(if coming.is_some() { button } else { row });
        draw_icon(icon, button.x + 19.0, button.y + 19.0, 16.0, page.ui.ink(SOFT + (1.0 - SOFT) * hover));
        if let Some(part) = coming {
            let track = Rect::new(row.x + 14.0, row.y + row.h - 7.0, row.w - 28.0, 3.0);
            Shape::new(track, 2.0).fill(theme().edge);
            Shape::new(Rect::new(track.x, track.y, (track.w * part.unwrap_or(1.0)).max(4.0), 3.0), 2.0).fill(page.ui.ink(1.0));
        }
        if stop {
            app.stop_downloading(piano);
        } else if pressed && coming.is_none() {
            app.download_piano(piano);
        }
    }
    if page.buttons(&[(Some(Icon::Outward), say("Where they come from"))]).is_some() {
        extensions::visit(app, offers[0].page);
    }
}

// ---- what you play on ----

/// where the music comes from: this computer, or a piano with a sound of its own
fn outside(app: &mut App, page: &mut Page) {
    app.find_devices();
    page.heading(say("Play through"));
    let chosen = app.settings.sound_device.clone();
    let mut names: Vec<String> = app.devices.lights.iter().map(|d| d.name.clone()).collect();
    // one that is switched off stays chosen
    names.extend(chosen.clone().filter(|name| !names.contains(name)));
    if names.is_empty() {
        page.fact(say("Connect a digital piano over USB or Bluetooth, and it can play the music with its own sound."));
        return;
    }
    if choice_row(page, say("This computer"), if chosen.is_none() { say("In use") } else { "" }, chosen.is_none(), 0.0) {
        app.play_through(None);
    }
    for name in names {
        let picked = chosen.as_ref() == Some(&name);
        let said = match picked {
            false => "",
            true if app.outside.as_ref() == Some(&name) => say("In use"),
            true => say("Not there"),
        };
        if choice_row(page, &name, said, picked, 0.0) && !picked && !app.play_through(Some(name.clone())) {
            app.say(crate::say!("“{name}” didn't answer. Another app may be using it", name = name));
        }
    }
    if chosen.is_some() {
        page.note(say("It plays with its own sound, as loud as you set it there. What you choose below is for this computer, and the metronome clicks here."));
    }
}

fn keyboard(app: &mut App, page: &mut Page) {
    // the lower row; the upper one is where the octave counts from
    let octave = app.base_octave - 1;
    let words = crate::say!("Z X C V start at C{octave} and Q W E R an octave higher. Comma and full stop move them down and up, and Tab is the pedal.", octave = octave);
    app.unsaved |= page.switch(say("Play with the typing keys"), &words, &mut app.settings.virtual_piano);

    app.find_devices();
    page.rule();
    page.heading(say("Piano"));
    if app.devices.pianos.is_empty() {
        page.fact(say("None found. Plug one in and it works at once."));
    }
    let one = app.settings.input_device.clone();
    // with only one there is nothing to choose, unless another was chosen
    if (app.devices.pianos.len() > 1 || one.is_some()) && choice_row(page, say("All of them"), if one.is_none() { say("In use") } else { "" }, one.is_none(), 0.0) {
        app.choose_keyboard(None);
    }
    for device in app.devices.pianos.clone() {
        let connected = app.input.listening().any(|name| name == device.name);
        let chosen = connected && (one.is_some() || app.devices.pianos.len() == 1);
        if choice_row(page, &device.name, if connected { say("Connected") } else { "" }, chosen, 0.0) && !app.choose_keyboard(Some(device.name.clone())) {
            app.say(crate::say!("“{name}” didn't answer. Another app may be using it", name = device.name));
        }
    }
    app.unsaved |= page.pick(say("Touch"), app.settings.touch.about(), &Touch::ALL.map(|touch| (touch, touch.name())), &mut app.settings.touch);

    page.rule();
    page.heading(say("Pedals, knobs and buttons"));
    controls(app, page);

    page.rule();
    page.heading(say("Light up the keys on"));
    if app.devices.lights.is_empty() {
        page.fact(say("No keyboard with lights found."));
    }
    for device in app.devices.lights.clone() {
        let connected = app.lights.connected_name.as_deref() == Some(device.name.as_str());
        if device_row(page, &device.name, connected) && !app.light_up((!connected).then(|| device.name.clone())) {
            app.say(crate::say!("“{name}” didn't answer. Another app may be using it", name = device.name));
        }
    }
}

/// What each pedal, knob and button does. There are more than anybody could
/// list, so the one you move is the one that shows.
fn controls(app: &mut App, page: &mut Page) {
    let moved = app.input.moved();
    let Some(Moved { control, value }) = moved else {
        page.fact(say("Sustain, middle, soft and swell pedals work by themselves, half way down as well. To have something else do a job, move it now and it shows up here."));
        changed_controls(app, page, None);
        return;
    };
    let now = app.settings.controls.get(&control).copied().unwrap_or(Role::usual(control));
    let words = crate::say!("You moved control {control}, which is at {value}%. It does this:", control = control, value = crate::i18n::fixed(value as f32 / 1.27, 0));
    page.fact(&words);
    if !page.finds(&Role::ALL.map(Role::name)) {
        return;
    }
    let chosen = page.ui.choices(page.x, page.y, page.w, &Role::ALL.map(Role::name), Role::ALL.iter().position(|r| *r == now).unwrap_or(0));
    page.y += Ui::choices_height(Role::ALL.len()) + 18.0;
    if let Some(i) = chosen {
        give_role(app, control, Role::ALL[i]);
    }
    changed_controls(app, page, Some(control));
}

fn give_role(app: &mut App, control: u8, role: Role) {
    if role == Role::usual(control) {
        app.settings.controls.remove(&control);
    } else {
        app.settings.controls.insert(control, role);
    }
    app.unsaved = true;
}

/// those you gave another job, but for the one that shows already
fn changed_controls(app: &mut App, page: &mut Page, but: Option<u8>) {
    for (control, role) in app.settings.controls.clone() {
        let name = crate::say!("Control {control}", control = control);
        if Some(control) == but || !page.finds(&[&name, role.name()]) {
            continue;
        }
        let gone = tall_row(page, &name, "", role.name(), false, 26.0);
        draw_icon(Icon::Close, page.x + page.w - 21.0, page.y - 30.0, 14.0, page.ui.ink(SOFT));
        if gone {
            give_role(app, control, Role::usual(control));
        }
    }
}

fn device_row(page: &mut Page, name: &str, connected: bool) -> bool {
    choice_row(page, name, if connected { say("In use") } else { "" }, connected, 0.0)
}

/// one of several to choose from, with a word at its end and `keep` free
/// beyond that
fn choice_row(page: &mut Page, name: &str, said: &str, chosen: bool, keep: f32) -> bool {
    page.finds(&[name]) && tall_row(page, name, "", said, chosen, keep)
}

/// room at the end of a row for a word like “Connected” or “310 MB”
const SAID: f32 = 84.0;
/// from one line under a name to the next
const UNDER: f32 = 18.0;

/// What is under the name of a row, on as many lines as it takes: who to thank
/// for something is never cut short.
fn lines_under(page: &Page, under: &str, end: f32) -> Vec<String> {
    if under.is_empty() { Vec::new() } else { page.ui.fonts.wrap(under, 13.0, Weight::Regular, page.w - 28.0 - end) }
}

/// how tall such a row is, with a word at its end and `keep` free beyond that
fn row_height(page: &Page, under: &str, keep: f32) -> f32 {
    height_under(page, under, keep + SAID)
}

fn height_under(page: &Page, under: &str, end: f32) -> f32 {
    match lines_under(page, under, end).len() {
        0 => 44.0,
        lines => 42.0 + lines as f32 * UNDER,
    }
}

/// the same with more under its name
fn tall_row(page: &mut Page, name: &str, under: &str, said: &str, chosen: bool, keep: f32) -> bool {
    // a row that keeps nothing free and says nothing has all of it for words
    let end = if keep == 0.0 && said.is_empty() { 0.0 } else { keep + SAID };
    let lines = lines_under(page, under, end);
    let row = Rect::new(page.x, page.y, page.w, height_under(page, under, end));
    page.y += row.h + 8.0;
    let ui = &mut *page.ui;
    let shape = Shape::new(row, 11.0);
    shape.fill(if chosen { theme().chosen } else { mix(theme().page, theme().panel, ui.hover(row)) });
    shape.outline(1.0, theme().edge);
    let said = ui.fonts.fit(said, 13.0, Weight::Regular, row.w * 0.4);
    let taken = ui.fonts.width(&said, 13.0, Weight::Regular);
    let room = row.w - 28.0 - keep - if taken > 0.0 { taken + 14.0 } else { 0.0 };
    ui.text(&ui.fonts.fit(name, 14.0, Weight::Medium, room), row.x + 14.0, row.y + if lines.is_empty() { 27.0 } else { 25.0 }, 14.0, Weight::Medium, 1.0);
    for (i, line) in lines.iter().enumerate() {
        ui.text(line, row.x + 14.0, row.y + 45.0 + i as f32 * UNDER, 13.0, Weight::Regular, SOFT);
    }
    ui.text_right(&said, row.x + row.w - 14.0 - keep, row.y + row.h / 2.0 + 5.0, 13.0, Weight::Regular, SOFT);
    ui.clicked(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loop_always_has_length() {
        assert_eq!(new_loop(0, None, 10, 60), Some((10, 13)));
        assert_eq!(new_loop(1, None, 10, 60), Some((7, 10)));
        assert_eq!(new_loop(1, Some((4, 12)), 20, 60), Some((4, 20)));
        // moving the start past the old end starts a new stretch from there
        assert_eq!(new_loop(0, Some((4, 12)), 30, 60), Some((30, 33)));
        // and ending before the old start does the same backwards
        assert_eq!(new_loop(1, Some((40, 50)), 30, 60), Some((27, 30)));
        // at either end of the piece there is less room
        assert_eq!(new_loop(0, None, 60, 60), Some((59, 59)));
        assert_eq!(new_loop(1, None, 1, 60), Some((0, 1)));
        assert_eq!(new_loop(2, Some((4, 12)), 30, 60), None);
    }

    #[test]
    fn sections_are_found_by_name() {
        assert_eq!(Tab::called("keyboard"), Some(Tab::Keyboard));
        assert_eq!((Tab::called("mirror"), Tab::called("Data")), (None, Some(Tab::Data)));
        // the scroll positions are kept in this order
        assert!(Tab::ALL.iter().enumerate().all(|(i, tab)| *tab as usize == i));
    }

    #[test]
    fn extensions_are_a_section_only_where_they_have_no_page() {
        assert!(Tab::on(Screen::Player).eq(Tab::ALL));
        assert!(!Tab::on(Screen::Library).any(|tab| tab == Tab::Extensions) && Tab::on(Screen::Library).count() == 8);
    }

    #[test]
    fn escape_is_done_with_the_search_first() {
        let mut pane = Pane::default();
        assert!(!pane.step_back());
        pane.open(Tab::Sound);
        pane.wanted = "tempo".into();
        assert!(pane.step_back() && pane.is_open() && !pane.is_seeking());
        assert!(pane.step_back() && !pane.is_open());
        // and another time it opens where you were, without what was looked for
        pane.wanted = "tempo".into();
        pane.toggle();
        assert!(pane.shown == Some(Tab::Sound));
        pane.toggle();
        assert!(!pane.is_open() && !pane.is_seeking());
    }
}
