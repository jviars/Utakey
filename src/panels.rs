//! What extensions put in the window: panels made of a few plain blocks, a
//! word over the falling notes, marks on the music, and lit keys.
//!
//! An extension only says what there is to show. The player draws it, in its
//! own way and with the extension's name on it, so that nothing it shows can
//! be taken for the player's own words, and everything looks as if it belonged.

use std::collections::BTreeMap;

use macroquad::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::i18n::say;
use crate::app::{App, Screen};
use crate::extension::Extension;
use crate::fields::{self, Field};
use crate::input::InputNote;
use crate::motion::settle;
use crate::render::falling::FallField;
use crate::registry::hex_color;
use crate::render::gfx::{alpha, clip_to, disc, fade, fill, mix, rgb, shadow, stroke, Shape};
use crate::render::palette::{is_pale, JET, SOFT};
use crate::render::piano::{is_black, PianoLayout, HIGHEST, LOWEST};
use crate::render::wallpaper::open_picture;
use crate::render::theme::{theme, Theme};
use crate::render::words::{Fonts, Weight};
use crate::ui::{draw_icon, Face, Icon, Scroll, Ui};

/// under Settings, the results, menus and cards
const LAYER: u8 = 3;
const WIDE: f32 = 296.0;
const PAD: f32 = 18.0;
/// the row with its name
const HEAD: f32 = 46.0;
const GAP: f32 = 12.0;
/// more than this is no longer a panel
const MOST_BLOCKS: usize = 40;
const MOST_PANELS: usize = 3;
const MOST_ITEMS: usize = 60;
/// so many of them fit beside Edit and Patterns
const MOST_IN_STUDIO: usize = 2;
const MOST_MARKS: usize = 4000;
/// a key that should not have been pressed
const WRONG: Color = rgb(0xF0846B);

pub fn main_panel() -> String {
    "main".into()
}

/// where a panel shows
#[derive(Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// beside the music
    #[default]
    Player,
    Home,
    Everywhere,
    /// a small one at the side of Home, above this week's practice
    Side,
    /// a page of its own, with a line in the bar at the side of Home
    Page,
    /// in the panel beside a song in the Studio, after Edit and Patterns
    Studio,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Panel {
    /// tells it from the other panels of the same extension
    #[serde(default = "main_panel")]
    pub panel: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub place: Place,
    /// beside its line in the bar at the side of Home; see `Icon::called`
    #[serde(default)]
    pub icon: String,
    pub blocks: Vec<Block>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Heading { text: String },
    Text {
        text: String,
        /// quieter than the rest
        #[serde(default)]
        soft: bool,
    },
    /// one large word or number, with a line beneath it
    Big {
        text: String,
        #[serde(default)]
        detail: String,
    },
    /// 0..1
    Progress {
        value: f32,
        #[serde(default)]
        label: String,
    },
    /// a small chart
    Bars {
        values: Vec<f32>,
        #[serde(default)]
        labels: Vec<String>,
        /// a line across it
        #[serde(default)]
        goal: Option<f32>,
    },
    /// two words to a line, one at either end
    Rows { rows: Vec<(String, String)> },
    Buttons { buttons: Vec<Press> },
    /// things to choose from, one to a line
    List { items: Vec<Item> },
    /// something to set; see `fields.rs`
    Field {
        #[serde(flatten)]
        field: Field,
        #[serde(default)]
        value: Option<Value>,
    },
    /// a few piano keys that can be played
    Keys {
        #[serde(default = "middle_c")]
        from: u8,
        #[serde(default = "octave_up")]
        to: u8,
        #[serde(default)]
        lit: Vec<u8>,
        #[serde(default)]
        wrong: Vec<u8>,
        /// write their names on the white ones
        #[serde(default)]
        names: bool,
    },
    Line,
}

fn middle_c() -> u8 {
    60
}

fn octave_up() -> u8 {
    72
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Press {
    pub id: String,
    pub label: String,
    /// the one you most likely want
    #[serde(default)]
    pub primary: bool,
}

/// one line of a list. The event says its id; the value is "play" if it was
/// the circle in front of it that was pressed
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub detail: String,
    /// it can be heard first
    #[serde(default)]
    pub play: bool,
}

/// a word written at a moment of the piece
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Mark {
    /// in seconds, or a bar counted from 1
    #[serde(default)]
    pub at: Option<f32>,
    #[serde(default)]
    pub bar: Option<usize>,
    pub text: String,
    /// a smaller line beneath one that stands over the notes
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub place: Written,
}

/// where a mark is written
#[derive(Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Written {
    /// at the left, coming down with the notes
    #[default]
    Beside,
    /// over the notes, standing still from this moment until the next. An
    /// empty one ends it
    Over,
    /// on the line at the top
    Timeline,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub at: f32,
    pub text: String,
    detail: String,
}

/// a page of an extension's, as the bar at the side lists it
pub struct Page {
    pub by: String,
    pub id: String,
    pub title: String,
    pub icon: Icon,
}

/// a panel in the window
struct Open {
    by: String,
    /// what the extension is called
    name: String,
    panel: Panel,
    folded: bool,
    /// how tall its blocks turned out
    tall: f32,
    scroll: Scroll,
    /// seconds since it came up
    age: f32,
}

#[derive(Default)]
pub struct Panels {
    open: Vec<Open>,
    /// a word and a smaller one, by extension
    labels: BTreeMap<String, (String, String)>,
    /// beside the notes, over them, and on the timeline
    beside: BTreeMap<String, Vec<Placed>>,
    over: BTreeMap<String, Vec<Placed>>,
    along: BTreeMap<String, Vec<Placed>>,
    /// keys, and until when
    lit: BTreeMap<String, (Vec<u8>, Option<f64>)>,
    /// shapes over the falling notes
    drawn: BTreeMap<String, Vec<Drawn>>,
    /// what they dress the app in; the last one has its way
    themes: Vec<(String, Theme)>,
    /// parts of the app they put away
    hidden: BTreeMap<String, Vec<&'static str>>,
    /// the key of a panel that the mouse holds down
    key: Option<u8>,
}

/// A place over the falling notes: a moment of the piece and a pitch, which
/// come down with the notes, or a part of the way across and down the space
/// they fall through, which stand still. Pitches may lie between two keys.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    #[serde(default)]
    pub at: Option<f32>,
    #[serde(default)]
    pub pitch: Option<f32>,
    #[serde(default)]
    pub x: Option<f32>,
    #[serde(default)]
    pub y: Option<f32>,
}

/// a shape an extension draws over the falling notes
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Drawn {
    Box {
        from: Spot,
        to: Spot,
        #[serde(default)]
        colour: Option<String>,
        /// 0..1
        #[serde(default = "whole")]
        strength: f32,
        /// only its edge, this many points wide
        #[serde(default)]
        edge: Option<f32>,
        /// how round its corners are
        #[serde(default)]
        round: f32,
    },
    Line {
        from: Spot,
        to: Spot,
        #[serde(default)]
        colour: Option<String>,
        #[serde(default = "whole")]
        strength: f32,
        #[serde(default = "two")]
        width: f32,
    },
    Dot {
        at: Spot,
        #[serde(default = "six")]
        size: f32,
        #[serde(default)]
        colour: Option<String>,
        #[serde(default = "whole")]
        strength: f32,
    },
    /// centred on its place
    Text {
        at: Spot,
        text: String,
        #[serde(default = "sixteen")]
        size: f32,
        #[serde(default)]
        colour: Option<String>,
        #[serde(default = "whole")]
        strength: f32,
    },
}

fn whole() -> f32 {
    1.0
}

fn two() -> f32 {
    2.0
}

fn six() -> f32 {
    6.0
}

fn sixteen() -> f32 {
    16.0
}

/// more shapes than anyone could follow
const MOST_SHAPES: usize = 1000;

impl Drawn {
    /// what is wrong with it?
    fn problem(&self) -> Option<String> {
        let (colour, spots) = match self {
            Drawn::Box { from, to, colour, .. } | Drawn::Line { from, to, colour, .. } => (colour, vec![from, to]),
            Drawn::Dot { at, colour, .. } | Drawn::Text { at, colour, .. } => (colour, vec![at]),
        };
        if spots.iter().any(|s| (s.at.is_none() && s.y.is_none()) || (s.pitch.is_none() && s.x.is_none())) {
            return Some(say("a place needs “pitch” or “x”, and “at” or “y”").into());
        }
        colour.as_ref().filter(|c| hex_color(c).is_none()).map(|c| crate::say!("“{colour}” isn't a colour like #ff9c7d", colour = c))
    }

    fn draw(&self, fonts: &Fonts, place: impl Fn(&Spot) -> Vec2, line: Color) {
        let ink = |colour: &Option<String>, strength: f32| alpha(colour.as_deref().and_then(hex_color).unwrap_or(line), strength.clamp(0.0, 1.0));
        match self {
            Drawn::Box { from, to, colour, strength, edge, round } => {
                let (a, b) = (place(from), place(to));
                let rect = Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs().max(1.0), (a.y - b.y).abs().max(1.0));
                let shape = Shape::new(rect, round.clamp(0.0, rect.w.min(rect.h) / 2.0));
                match edge {
                    Some(edge) => shape.outline(edge.clamp(0.5, 20.0), ink(colour, *strength)),
                    None => shape.fill(ink(colour, *strength)),
                }
            }
            Drawn::Line { from, to, colour, strength, width } => stroke(&[place(from), place(to)], false, width.clamp(0.5, 40.0), ink(colour, *strength)),
            Drawn::Dot { at, size, colour, strength } => disc(place(at).x, place(at).y, size.clamp(0.5, 400.0), ink(colour, *strength)),
            Drawn::Text { at, text, size, colour, strength } => fonts.centred(&short(text, 120), place(at).x, place(at).y, size.clamp(8.0, 200.0), Weight::Semi, ink(colour, *strength)),
        }
    }
}


fn short(text: &str, most: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(most).collect()
}

impl Panels {
    pub fn show(&mut self, by: &str, name: &str, mut panel: Panel) -> Result<(), String> {
        if panel.blocks.len() > MOST_BLOCKS {
            return Err(crate::say!("a panel may have up to {count} blocks", count = MOST_BLOCKS));
        }
        for block in &mut panel.blocks {
            match block {
                Block::Field { field, .. } => {
                    if let Some(why) = field.wrong() {
                        return Err(crate::say!("the field “{name}” {problem}", name = field.id, problem = why));
                    }
                }
                Block::Buttons { buttons } if buttons.len() > 12 => return Err(say("a row of buttons may have up to 12").into()),
                Block::List { items } if items.len() > MOST_ITEMS => return Err(crate::say!("a list may have up to {count} lines", count = MOST_ITEMS)),
                Block::Bars { values, .. } if values.len() > 31 => return Err(say("a chart may have up to 31 bars").into()),
                Block::Keys { from, to, .. } => {
                    // whole keys at either end, and at least an octave to play on
                    let white = |p: u8, step: i8| if is_black(p) { p.saturating_add_signed(step) } else { p };
                    *from = white((*from).clamp(LOWEST, HIGHEST - 12), -1);
                    *to = white((*to).clamp(*from + 11, HIGHEST).min(*from + 36), 1).min(HIGHEST);
                }
                _ => {}
            }
        }
        panel.title = short(&panel.title, 60);
        if let Some(open) = self.open.iter_mut().find(|o| o.by == by && o.panel.panel == panel.panel) {
            open.panel = panel;
            return Ok(());
        }
        if self.open.iter().filter(|o| o.by == by).count() == MOST_PANELS {
            return Err(crate::say!("an extension may have up to {count} panels", count = MOST_PANELS));
        }
        self.open.push(Open { by: by.into(), name: name.into(), panel, folded: false, tall: 0.0, scroll: Scroll::default(), age: 0.0 });
        Ok(())
    }

    pub fn close(&mut self, by: &str, panel: &str) {
        self.open.retain(|o| o.by != by || o.panel.panel != panel);
    }

    /// everything one extension put up
    pub fn forget(&mut self, by: &str) {
        self.open.retain(|o| o.by != by);
        self.labels.remove(by);
        self.lit.remove(by);
        self.drawn.remove(by);
        self.hidden.remove(by);
        self.dress(by, None);
        self.written().into_iter().for_each(|all| drop(all.remove(by)));
    }

    fn written(&mut self) -> [&mut BTreeMap<String, Vec<Placed>>; 3] {
        [&mut self.beside, &mut self.over, &mut self.along]
    }

    /// shapes over the falling notes, in place of the ones from before
    pub fn draw(&mut self, by: &str, shapes: Vec<Drawn>) -> Result<(), String> {
        if shapes.len() > MOST_SHAPES {
            return Err(crate::say!("no more than {count} shapes at a time", count = MOST_SHAPES));
        }
        if let Some(problem) = shapes.iter().find_map(Drawn::problem) {
            return Err(problem);
        }
        self.drawn.insert(by.into(), shapes);
        Ok(())
    }

    pub fn dress(&mut self, by: &str, theme: Option<Theme>) {
        self.themes.retain(|(who, _)| who != by);
        self.themes.extend(theme.map(|theme| (by.into(), theme)));
    }

    pub fn theme(&self) -> Option<Theme> {
        self.themes.last().map(|(_, theme)| *theme)
    }

    /// you chose something yourself
    pub fn undress(&mut self) {
        self.themes.clear();
    }

    pub fn reveal(&mut self, part: &str) {
        self.hidden.values_mut().for_each(|parts| parts.retain(|p| *p != part));
    }

    /// whose theme the app wears, and who keeps parts of it away
    pub fn changed_by(&self) -> (Option<&str>, Vec<&str>) {
        let hiding = self.hidden.iter().filter(|(_, parts)| !parts.is_empty()).map(|(by, _)| by.as_str());
        (self.themes.last().map(|(by, _)| by.as_str()), hiding.collect())
    }

    pub fn hide(&mut self, by: &str, parts: Vec<&'static str>) {
        self.hidden.insert(by.into(), parts);
    }

    pub fn hides(&self, part: &str) -> bool {
        self.hidden.values().flatten().any(|h| *h == part)
    }

    /// the pages extensions have beside Home
    pub fn pages(&self) -> Vec<Page> {
        self.at(Place::Page)
    }

    /// and the ones in the Studio
    pub fn in_studio(&self) -> Vec<Page> {
        let mut all = self.at(Place::Studio);
        all.truncate(MOST_IN_STUDIO);
        all
    }

    fn at(&self, place: Place) -> Vec<Page> {
        let title = |o: &Open| if o.panel.title.is_empty() { o.name.clone() } else { o.panel.title.clone() };
        let page = |o: &Open| Page { by: o.by.clone(), id: o.panel.panel.clone(), title: title(o), icon: Icon::called(&o.panel.icon).unwrap_or(Icon::Tiles) };
        self.open.iter().filter(|o| o.panel.place == place).map(page).collect()
    }

    /// what was written on the last piece means nothing on the next
    pub fn forget_music(&mut self) {
        self.drawn.clear();
        self.labels.clear();
        self.lit.clear();
        self.written().into_iter().for_each(BTreeMap::clear);
    }

    pub fn label(&mut self, by: &str, text: &str, detail: &str) {
        if text.trim().is_empty() {
            self.labels.remove(by);
        } else {
            self.labels.insert(by.into(), (short(text, 40), short(detail, 60)));
        }
    }

    /// `time_of` knows when a bar begins
    pub fn mark(&mut self, by: &str, marks: Vec<Mark>, time_of: impl Fn(usize) -> f32) -> Result<(), String> {
        if marks.len() > MOST_MARKS {
            return Err(crate::say!("a piece may have up to {count} marks", count = MOST_MARKS));
        }
        let mut new: [Vec<Placed>; 3] = Default::default();
        for mark in marks {
            let at = mark.at.or(mark.bar.map(|bar| time_of(bar.saturating_sub(1)))).ok_or(say("a mark needs “at” or “bar”"))?;
            new[mark.place as usize].push(Placed { at, text: short(&mark.text, 24), detail: short(&mark.detail, 40) });
        }
        for (all, mut new) in self.written().into_iter().zip(new) {
            new.sort_by(|a, b| a.at.total_cmp(&b.at));
            all.insert(by.into(), new);
        }
        Ok(())
    }

    /// what stands over the notes at `t`: a word, and a smaller one
    fn over(&self, t: f32) -> Vec<(&str, &str)> {
        let marks = self.over.values().filter_map(|marks| marks[..marks.partition_point(|m| m.at <= t + 0.02)].last());
        let marks = marks.filter(|m| !m.text.trim().is_empty()).map(|m| (m.text.as_str(), m.detail.as_str()));
        self.labels.values().map(|(text, detail)| (text.as_str(), detail.as_str())).chain(marks).collect()
    }

    /// what is written on the timeline
    pub fn on_timeline(&self) -> impl Iterator<Item = &Placed> {
        self.along.values().flatten()
    }

    pub fn light(&mut self, by: &str, keys: Vec<u8>, until: Option<f64>) {
        if keys.is_empty() {
            self.lit.remove(by);
        } else {
            self.lit.insert(by.into(), (keys.into_iter().filter(|p| (LOWEST..=HIGHEST).contains(p)).collect(), until));
        }
    }

    /// the keys the extensions light up at `now`
    pub fn lit(&mut self, now: f64) -> Vec<u8> {
        self.lit.retain(|_, (_, until)| until.is_none_or(|until| now < until));
        self.lit.values().flat_map(|(keys, _)| keys.iter().copied()).collect()
    }

    /// is any of them to be seen here?
    pub fn any(&self, screen: Screen) -> bool {
        self.open.iter().any(|o| o.belongs(screen))
    }

    /// does one of them have keys to play on?
    pub fn plays(&self, screen: Screen) -> bool {
        self.open.iter().any(|o| o.belongs(screen) && o.panel.blocks.iter().any(|b| matches!(b, Block::Keys { .. })))
    }

    /// The cards one under the other in `area`, each with how much of it there
    /// is room for. What doesn't fit keeps only its name.
    fn laid_out(&self, screen: Screen, area: Rect) -> Vec<(usize, Rect)> {
        let shown: Vec<usize> = (0..self.open.len()).filter(|i| self.open[*i].belongs(screen)).collect();
        let w = WIDE.min(area.w);
        let whole = |i: usize| if self.open[i].folded { HEAD } else { HEAD + self.open[i].tall };
        let mut y = area.y;
        let mut out = Vec::new();
        for (n, i) in shown.iter().enumerate() {
            // the ones after it need at least their names
            let others = (shown.len() - n - 1) as f32 * (HEAD + GAP);
            let room = (area.y + area.h - y - others).max(HEAD);
            let h = whole(*i).min(room);
            let h = if h < HEAD + 60.0 && h < whole(*i) { HEAD } else { h };
            out.push((*i, Rect::new((area.x + area.w - w).round(), y.round(), w, h.round())));
            y += h + GAP;
        }
        // on Home they stand on the ground
        if screen == Screen::Library {
            let down = (area.y + area.h - (y - GAP)).max(0.0).round();
            out.iter_mut().for_each(|(_, rect)| rect.y += down);
        }
        out
    }
}

impl Open {
    fn belongs(&self, screen: Screen) -> bool {
        match self.panel.place {
            Place::Player => screen == Screen::Player,
            Place::Home => screen == Screen::Library,
            Place::Everywhere => true,
            Place::Side | Place::Page | Place::Studio => false,
        }
    }
}

/// before anything answers the mouse: where the cards will be
pub fn announce(app: &App, ui: &mut Ui, area: Rect) {
    for (_, rect) in app.panels.laid_out(app.screen, area) {
        ui.cover(LAYER, rect);
    }
}

/// what happened in a panel, for the extension it belongs to
type News = Vec<(String, Value)>;

pub fn update_and_draw(app: &mut App, ui: &mut Ui, area: Rect) {
    let places = app.panels.laid_out(app.screen, area);
    let mut news = News::new();
    ui.on_layer(LAYER);
    let mut closed = None;
    for (i, rect) in places {
        let open = &mut app.panels.open[i];
        open.age += ui.step();
        let there = settle(open.age / 0.2);
        ui.alpha = there;
        let rect = Rect { y: rect.y + ((1.0 - there) * 10.0).round(), ..rect };
        ui.sheet_shadow(rect, 16.0);
        let shape = Shape::new(rect, 16.0);
        shape.fill(ui.tone(theme().page));
        shape.outline(1.0, ui.tone(theme().edge));

        let title = if open.panel.title.is_empty() { open.name.clone() } else { open.panel.title.clone() };
        let (x, inner) = (rect.x + PAD, rect.w - PAD * 2.0);
        let line = rect.y + 28.0;
        let room = inner - 56.0;
        let w = ui.text(&ui.fonts.fit(&title, 14.0, Weight::Semi, room), x, line, 14.0, Weight::Semi, 1.0);
        // signed, unless the title already is its name
        if title != open.name && room - w > 50.0 {
            ui.text(&ui.fonts.fit(&open.name, 12.0, Weight::Regular, room - w - 10.0), x + w + 10.0, line, 12.0, Weight::Regular, SOFT);
        }
        if ui.icon(rect.x + rect.w - 24.0, rect.y + 23.0, Icon::Close) {
            closed = Some(i);
        }
        if ui.icon(rect.x + rect.w - 54.0, rect.y + 23.0, if open.folded { Icon::Sort } else { Icon::Fold }) {
            open.folded ^= true;
        }
        if rect.h > HEAD {
            let view = Rect::new(rect.x + 1.0, rect.y + HEAD, rect.w - 2.0, rect.h - HEAD - 1.0);
            let mut scroll = std::mem::take(&mut open.scroll);
            let top = if open.tall > view.h + 2.0 { scroll.begin(ui, view) } else { view.y };
            let (by, id) = (open.by.clone(), open.panel.panel.clone());
            let foot = blocks(ui, &mut open.panel.blocks, (&by, &id), (x, inner), top, &mut app.panels.key, &app.input, &mut news);
            if open.tall > view.h + 2.0 {
                scroll.end(ui, view, foot);
            }
            open.scroll = scroll;
            open.tall = foot - top + 1.0;
        } else if open.tall == 0.0 {
            // it hasn't been drawn yet, so nobody knows how tall it is
            open.tall = 80.0;
        }
        ui.alpha = 1.0;
    }
    ui.on_layer(0);
    if app.panels.key.is_some() && !ui.down {
        let pitch = app.panels.key.take().unwrap_or_default();
        app.input.push_local(InputNote { pitch, vel: 0, on: false });
    }
    if let Some(i) = closed {
        let gone = app.panels.open.remove(i);
        news.push((gone.by, json!({ "event": "panel_closed", "panel": gone.panel.panel })));
    }
    for (by, event) in news {
        app.host.tell(&by, event);
    }
}

/// a page of an extension's own; gives where it ends
pub fn page(app: &mut App, ui: &mut Ui, (by, id): (&str, &str), x: f32, y: f32, w: f32) -> f32 {
    let mut news = News::new();
    let Some(open) = app.panels.open.iter_mut().find(|o| o.by == by && o.panel.panel == id) else { return y };
    let foot = blocks(ui, &mut open.panel.blocks, (by, id), (x, w), y, &mut app.panels.key, &app.input, &mut news);
    for (by, event) in news {
        app.host.tell(&by, event);
    }
    foot
}

/// The small ones at the side of Home, their feet at `foot`. Gives where the
/// highest begins.
pub fn at_the_side(app: &mut App, ui: &mut Ui, x: f32, w: f32, foot: f32, ceiling: f32) -> f32 {
    let mut news = News::new();
    let mut foot = foot;
    for open in app.panels.open.iter_mut().filter(|o| o.panel.place == Place::Side).rev() {
        let h = open.tall.max(40.0);
        if foot - h - 34.0 < ceiling {
            break;
        }
        let rect = Rect::new(x, (foot - h - 34.0).round(), w, h + 34.0);
        let shape = Shape::new(rect, 14.0);
        shape.fill(theme().page);
        shape.outline(1.0, theme().line);
        let title = if open.panel.title.is_empty() { &open.name } else { &open.panel.title };
        ui.text(&ui.fonts.fit(title, 13.0, Weight::Regular, w - 28.0), x + 14.0, rect.y + 28.0, 13.0, Weight::Regular, SOFT);
        let (by, id) = (open.by.clone(), open.panel.panel.clone());
        let top = rect.y + 34.0;
        open.tall = blocks(ui, &mut open.panel.blocks, (&by, &id), (x + 14.0, w - 28.0), top, &mut app.panels.key, &app.input, &mut news) - top;
        foot = rect.y - 10.0;
    }
    for (by, event) in news {
        app.host.tell(&by, event);
    }
    foot
}

/// the blocks of a panel, from `y` down; gives where they end
#[allow(clippy::too_many_arguments)]
fn blocks(ui: &mut Ui, blocks: &mut [Block], (by, panel): (&str, &str), (x, w): (f32, f32), y: f32, key: &mut Option<u8>, input: &crate::input::InputHub, news: &mut News) -> f32 {
    let mut y = y;
    let mut tell = |id: &str, value: Value| news.push((by.to_string(), json!({ "event": "panel", "panel": panel, "id": id, "value": value })));
    for block in blocks {
        match block {
            Block::Heading { text } => {
                ui.text(&ui.fonts.fit(text, 15.0, Weight::Semi, w), x, y + 16.0, 15.0, Weight::Semi, 1.0);
                y += 28.0;
            }
            Block::Text { text, soft } => y = ui.paragraph(&short(text, 600), x, y - 2.0, w, 14.0, if *soft { SOFT } else { 1.0 }) + 6.0,
            Block::Big { text, detail } => {
                let size = (30.0 * w / ui.fonts.width(text, 30.0, Weight::Semi).max(1.0)).clamp(15.0, 30.0);
                ui.text(&ui.fonts.fit(text, size, Weight::Semi, w), x, y + 27.0, size, Weight::Semi, 1.0);
                y += 36.0;
                if !detail.is_empty() {
                    y = ui.paragraph(&short(detail, 200), x, y - 2.0, w, 13.0, SOFT) + 2.0;
                }
                y += 4.0;
            }
            Block::Progress { value, label } => {
                let along = value.clamp(0.0, 1.0);
                fill(x, y + 4.0, w, 6.0, 3.0, ui.tone(theme().edge));
                if along > 0.0 {
                    fill(x, y + 4.0, (w * along).max(6.0), 6.0, 3.0, ui.ink(1.0));
                }
                y += 18.0;
                if !label.is_empty() {
                    ui.text(&ui.fonts.fit(label, 13.0, Weight::Regular, w), x, y + 11.0, 13.0, Weight::Regular, SOFT);
                    y += 20.0;
                }
                y += 4.0;
            }
            Block::Bars { values, labels, goal } => y = bars(ui, values, labels, *goal, (x, w), y) + 8.0,
            Block::Rows { rows } => {
                for (left, right) in rows.iter().take(24) {
                    let taken = ui.fonts.width(right, 13.0, Weight::Medium).min(w * 0.6);
                    ui.text(&ui.fonts.fit(left, 13.0, Weight::Regular, w - taken - 10.0), x, y + 13.0, 13.0, Weight::Regular, SOFT);
                    ui.text_right(&ui.fonts.fit(right, 13.0, Weight::Medium, w * 0.6), x + w, y + 13.0, 13.0, Weight::Medium, 1.0);
                    y += 22.0;
                }
                y += 4.0;
            }
            Block::Buttons { buttons } => {
                // all the same width, as many beside each other as their words allow
                let widest = buttons.iter().map(|b| ui.button_width(None, &b.label)).fold(1.0, f32::max);
                let columns = (((w + 8.0) / (widest + 8.0)) as usize).clamp(1, 4).min(buttons.len().max(1));
                // on a page of its own there is more room than a button needs
                let each = ((w - 8.0 * (columns - 1) as f32) / columns as f32).min(widest.max(WIDE - PAD * 2.0));
                for (i, button) in buttons.iter().enumerate() {
                    let rect = Rect::new(x + (i % columns) as f32 * (each + 8.0), y + (i / columns) as f32 * 44.0, each, 36.0);
                    if ui.button(rect, None, &button.label, if button.primary { Face::Primary } else { Face::Plain }) {
                        tell(&button.id, Value::Null);
                    }
                }
                y += buttons.len().div_ceil(columns) as f32 * 44.0 + 2.0;
            }
            Block::List { items } => {
                for item in items {
                    let row = Rect::new(x - 8.0, y, w + 16.0, 46.0);
                    let circle = Rect::new(x, y + 8.0, 30.0, 30.0);
                    let hover = ui.hover(row);
                    fill(row.x, row.y, row.w, row.h, 10.0, ui.ink(0.05 * hover));
                    let mut left = x;
                    let mut played = false;
                    if item.play {
                        let over = ui.hover(circle);
                        disc(x + 15.0, y + 23.0, 15.0, ui.tone(mix(theme().panel, theme().chosen, over)));
                        draw_icon(Icon::Play, x + 15.5, y + 23.0, 13.0, ui.ink(1.0));
                        played = ui.clicked(circle);
                        left += 41.0;
                    }
                    let room = x + w - left;
                    let taken = ui.text(&ui.fonts.fit(&item.label, 14.0, Weight::Medium, room), left, y + 28.0, 14.0, Weight::Medium, 1.0);
                    if !item.detail.is_empty() && room - taken > 40.0 {
                        ui.text_right(&ui.fonts.fit(&item.detail, 12.5, Weight::Regular, room - taken - 12.0), x + w, y + 27.5, 12.5, Weight::Regular, SOFT);
                    }
                    if played {
                        tell(&item.id, json!("play"));
                    } else if ui.clicked(row) {
                        tell(&item.id, Value::Null);
                    }
                    y += 46.0;
                }
                y += 6.0;
            }
            Block::Field { field, value } => {
                let now = field.value(value.as_ref());
                let (foot, set) = fields::draw(ui, field, &now, &format!("{by}/{panel}/{}", field.id), (x, w), y);
                y = foot;
                if let Some(set) = set {
                    tell(&field.id, set.clone());
                    *value = Some(set);
                }
            }
            Block::Keys { from, to, lit, wrong, names } => {
                let rect = Rect::new(x, y + 2.0, w, 92.0);
                let pressed = keys(ui, rect, (*from, *to), lit, wrong, *names, *key);
                if pressed != *key && ui.down {
                    if let Some(pitch) = key.take() {
                        input.push_local(InputNote { pitch, vel: 0, on: false });
                    }
                    if let Some(pitch) = pressed {
                        input.push_local(InputNote { pitch, vel: 88, on: true });
                    }
                    *key = pressed;
                }
                y += 106.0;
            }
            Block::Line => {
                draw_rectangle(x, (y + 4.0).round(), w, 1.0, ui.tone(theme().line));
                y += 16.0;
            }
        }
    }
    y + 10.0
}

fn bars(ui: &Ui, values: &[f32], labels: &[String], goal: Option<f32>, (x, w): (f32, f32), y: f32) -> f32 {
    const TALL: f32 = 48.0;
    let most = values.iter().copied().chain(goal).fold(0.0001, f32::max);
    let step = (w + 4.0) / values.len().max(1) as f32;
    let foot = y + TALL + 2.0;
    for (i, value) in values.iter().enumerate() {
        let h = (value.max(0.0) / most * TALL).max(3.0);
        fill(x + i as f32 * step, foot - h, step - 4.0, h, 3.0, ui.tone(if *value > 0.0 { theme().ink } else { theme().edge }));
    }
    if let Some(goal) = goal.filter(|g| *g > 0.0) {
        draw_rectangle(x, (foot - goal / most * TALL).round(), w, 1.0, ui.tone(theme().idle));
    }
    if labels.is_empty() {
        return foot;
    }
    for (i, label) in labels.iter().enumerate().take(values.len()) {
        let label = ui.fonts.fit(label, 12.0, Weight::Regular, step);
        ui.centred(&label, x + i as f32 * step + (step - 4.0) / 2.0, foot + 13.0, 12.0, Weight::Regular, SOFT);
    }
    foot + 20.0
}

/// a few piano keys; gives the one the mouse holds down
fn keys(ui: &mut Ui, rect: Rect, (from, to): (u8, u8), lit: &[u8], wrong: &[u8], names: bool, held: Option<u8>) -> Option<u8> {
    let whites = (from..=to).filter(|p| !is_black(*p)).count().max(1) as f32;
    let white_w = rect.w / whites;
    let place = |p: u8| {
        let before = (from..p).filter(|q| !is_black(*q)).count() as f32;
        if is_black(p) { Rect::new(rect.x + before * white_w - white_w * 0.3, rect.y, white_w * 0.6, rect.h * 0.6) } else { Rect::new(rect.x + before * white_w, rect.y, white_w, rect.h) }
    };
    // blacks first: they lie on top
    let over = (from..=to).filter(|p| is_black(*p)).chain((from..=to).filter(|p| !is_black(*p))).find(|p| place(*p).contains(ui.mouse));
    let down = if ui.pressed(rect) || held.is_some() && ui.down { over } else { None };

    let colour = |p: u8| {
        if wrong.contains(&p) { Some(WRONG) } else if lit.contains(&p) || down == Some(p) { Some(theme().accent) } else { None }
    };
    for p in (from..=to).filter(|p| !is_black(*p)) {
        let r = place(p);
        let key = Shape::radii(Rect::new(r.x + 0.5, r.y, r.w - 1.0, r.h), 3.0, 5.0);
        key.fill(ui.tone(colour(p).unwrap_or(if ui.hovering(r) && over == Some(p) { mix(WHITE, JET, 0.05) } else { WHITE })));
        key.outline(1.0, ui.tone(if colour(p) == Some(theme().accent) { theme().accent_edge } else { theme().idle }));
        if names && white_w > 14.0 {
            let name = crate::labels::label_for(crate::labels::LabelKind::English, p, 0, None).unwrap_or_default();
            ui.centred(&name, r.x + r.w / 2.0, r.y + r.h - 14.0, 12.0, Weight::Regular, SOFT);
        }
    }
    for p in (from..=to).filter(|p| is_black(*p)) {
        let key = Shape::radii(place(p), 0.0, 3.0);
        key.fill(ui.tone(colour(p).unwrap_or(JET)));
        if colour(p).is_some() {
            key.outline(1.0, ui.ink(0.5));
        }
    }
    down
}

/// What the extensions write over the falling notes: words that come down with
/// them at the left, and one that stands still.
pub fn on_the_music(app: &App, ui: &Ui, piano: &PianoLayout, field: &FallField, t: f32, music: f32) {
    let palette = app.palette();
    let left = 16.0;
    let place = |spot: &Spot| {
        // a pitch between two keys lies between their middles
        let x = |pitch: f32| {
            let pitch = pitch.clamp(LOWEST as f32, HIGHEST as f32);
            let middle = |p: usize| piano.x[p] + piano.w[p] / 2.0;
            let (below, part) = (pitch.floor() as usize, pitch.fract());
            if part == 0.0 { middle(below) } else { middle(below) * (1.0 - part) + middle(below + 1) * part }
        };
        let y = |at: f32| (piano.top - (at - t) * field.speed).clamp(field.ceiling - 4000.0, piano.top + 4000.0);
        let still = |y: f32| field.ceiling + (piano.top - field.ceiling) * y;
        vec2(spot.pitch.map_or(music * spot.x.unwrap_or(0.0), x), spot.at.map_or(still(spot.y.unwrap_or(0.0)), y))
    };
    if app.panels.drawn.values().any(|shapes| !shapes.is_empty()) {
        clip_to(Rect::new(0.0, field.ceiling, music, piano.top - field.ceiling), || {
            app.panels.drawn.values().flatten().for_each(|shape| shape.draw(&ui.fonts, place, palette.line()));
        });
    }
    let ground = alpha(mix(palette.ground, if palette.is_light() { WHITE } else { BLACK }, 0.15), 0.82);
    for placed in app.panels.beside.values().flatten() {
        let y = piano.top - (placed.at - t) * field.speed;
        if y < field.ceiling || y > piano.top + 2.0 {
            continue;
        }
        let seen = field.seen(y - 24.0);
        let w = ui.fonts.width(&placed.text, 14.0, Weight::Semi);
        fill(left - 8.0, y - 26.0, w + 16.0, 22.0, 7.0, fade(ground, seen));
        ui.fonts.draw(&placed.text, left, y - 10.0, 14.0, Weight::Semi, fade(palette.line(), seen));
    }
    // in the middle, where the eye already is
    let mut y = field.ceiling + 20.0;
    for (text, detail) in app.panels.over(t) {
        let (w, small) = (ui.fonts.width(text, 26.0, Weight::Semi), ui.fonts.width(detail, 13.0, Weight::Regular));
        let wide = w.max(small) + 36.0;
        let h = if detail.is_empty() { 46.0 } else { 64.0 };
        let x = ((music - wide) / 2.0).round();
        ui.sheet_shadow(Rect::new(x, y, wide, h), 14.0);
        fill(x, y, wide, h, 14.0, theme().page);
        ui.fonts.centred(text, music / 2.0, y + 23.0, 26.0, Weight::Semi, theme().ink);
        if !detail.is_empty() {
            ui.fonts.centred(detail, music / 2.0, y + 48.0, 13.0, Weight::Regular, alpha(theme().ink, SOFT));
        }
        y += h + 10.0;
    }
}

/// The small pictures extensions are known by, and the large ones that show
/// them at work, each read once.
#[derive(Default)]
pub struct Badges {
    small: BTreeMap<String, Option<Texture2D>>,
    large: BTreeMap<(String, usize), Option<Texture2D>>,
}

impl Badges {
    /// an extension changed, and its picture may have too
    pub fn forget(&mut self, id: &str) {
        self.small.remove(id);
        self.large.retain(|(of, _), _| of != id);
    }

    pub fn of(&mut self, extension: &Extension) -> Option<Texture2D> {
        const ACROSS: u32 = 200;
        let read = || {
            let picture = open_picture(extension.icon.as_ref()?).ok()?;
            let small = ::image::DynamicImage::ImageRgb8(picture).resize_to_fill(ACROSS, ACROSS, ::image::imageops::FilterType::Lanczos3).to_rgba8();
            let texture = Texture2D::from_rgba8(ACROSS as u16, ACROSS as u16, small.as_raw());
            texture.set_filter(FilterMode::Linear);
            Some(texture)
        };
        self.small.entry(extension.id.clone()).or_insert_with(read).clone()
    }

    /// one of the pictures of it at work
    pub fn picture(&mut self, extension: &Extension, which: usize) -> Option<Texture2D> {
        /// as wide as they are ever shown
        const ACROSS: u32 = 1280;
        let read = || {
            let picture = ::image::DynamicImage::ImageRgb8(open_picture(extension.pictures.get(which)?).ok()?);
            let picture = if picture.width() > ACROSS { picture.resize(ACROSS, u32::MAX, ::image::imageops::FilterType::Lanczos3) } else { picture };
            let texture = Texture2D::from_rgba8(picture.width() as u16, picture.height() as u16, &picture.to_rgba8());
            texture.set_filter(FilterMode::Linear);
            Some(texture)
        };
        self.large.entry((extension.id.clone(), which)).or_insert_with(read).clone()
    }
}

/// A tile with an extension's own picture, or the first letter of its name on
/// its colour. That colour also glows beneath it, as strongly as `glow` says.
pub fn draw_badge(ui: &Ui, picture: Option<&Texture2D>, extension: &Extension, rect: Rect, glow: f32) {
    let (shape, tint) = (Shape::new(rect, rect.w * 0.24), extension.tint());
    if glow > 0.0 {
        let under = Rect::new(rect.x + rect.w * 0.08, rect.y + rect.h * 0.14, rect.w * 0.84, rect.h * 0.9);
        shadow(under, rect.w * 0.24, rect.w * 0.3, ui.tone(alpha(tint, 0.42 * glow)));
    }
    match picture {
        Some(picture) => shape.picture(picture, Rect::new(0.0, 0.0, 1.0, 1.0), ui.tone(WHITE)),
        None => {
            shape.gradient(ui.tone(mix(tint, WHITE, 0.2)), ui.tone(mix(tint, BLACK, 0.06)));
            let letter = extension.name.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().to_string();
            let ink = if is_pale(tint) { JET } else { WHITE };
            ui.fonts.centred(&letter, rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, rect.w * 0.46, Weight::Semi, ui.tone(ink));
        }
    }
    shape.outline(1.0, ui.ink(0.08));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(text: &str) -> Panel {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_panel_is_replaced_not_repeated() {
        let mut panels = Panels::default();
        panels.show("a", "A", panel(r#"{"blocks":[{"type":"line"}]}"#)).unwrap();
        panels.show("a", "A", panel(r#"{"blocks":[]}"#)).unwrap();
        panels.show("a", "A", panel(r#"{"panel":"two","place":"home","blocks":[]}"#)).unwrap();
        assert_eq!(panels.open.len(), 2);
        assert!(panels.any(Screen::Player) && panels.any(Screen::Library));
        panels.show("a", "A", panel(r#"{"panel":"three","blocks":[]}"#)).unwrap();
        assert!(panels.show("a", "A", panel(r#"{"panel":"four","blocks":[]}"#)).is_err());
        panels.close("a", "main");
        assert_eq!(panels.open.len(), 2);
        panels.forget("a");
        assert!(panels.open.is_empty());
    }

    #[test]
    fn what_an_extension_changed_goes_with_it() {
        let mut panels = Panels::default();
        let shapes = |text: &str| serde_json::from_str::<Vec<Drawn>>(text).unwrap();
        panels.draw("a", shapes(r#"[{"shape":"dot","at":{"at":2,"pitch":60.5}},{"shape":"text","at":{"x":0.5,"at":3},"text":"Hi"}]"#)).unwrap();
        panels.show("a", "A", panel(r#"{"place":"page","icon":"chart","title":"Mine","blocks":[]}"#)).unwrap();
        panels.hide("a", vec!["week", "card"]);
        panels.hide("b", vec!["week"]);
        let dark = Theme { ink: WHITE, ..Theme::LIGHT };
        panels.dress("a", Some(dark));
        assert!(panels.theme() == Some(dark) && panels.hides("card") && panels.pages()[0].title == "Mine");
        // a page is a place of its own, not a panel over Home
        assert!(!panels.any(Screen::Library) && !panels.any(Screen::Player));
        panels.forget("a");
        assert!(panels.theme().is_none() && panels.drawn.is_empty() && panels.pages().is_empty());
        assert!(panels.hides("week") && !panels.hides("card"), "the other one still hides its own");
    }

    #[test]
    fn shapes_that_make_no_sense_are_refused() {
        let mut panels = Panels::default();
        let mut refused = |text: &str| panels.draw("a", serde_json::from_str(text).unwrap()).unwrap_err();
        assert!(refused(r#"[{"shape":"dot","at":{"pitch":60}}]"#).contains("“at” or “y”"));
        assert!(refused(r#"[{"shape":"line","from":{"x":0,"y":0},"to":{"y":1}}]"#).contains("“pitch” or “x”"));
        assert!(refused(r#"[{"shape":"dot","at":{"x":0,"y":0},"colour":"red"}]"#).contains("red"));
        assert!(panels.drawn.is_empty(), "nothing of it is kept");
    }

    #[test]
    fn a_panel_that_makes_no_sense_is_refused() {
        let mut panels = Panels::default();
        let bad = panel(r#"{"blocks":[{"type":"field","id":"x","label":"X","options":["One"]}]}"#);
        assert!(panels.show("a", "A", bad).unwrap_err().contains("two to twelve"));
        // odd keys are put right rather than refused
        panels.show("a", "A", panel(r#"{"blocks":[{"type":"keys","from":61,"to":62}]}"#)).unwrap();
        let Block::Keys { from, to, .. } = panels.open[0].panel.blocks[0] else { panic!() };
        assert_eq!((from, to), (60, 71));
    }

    #[test]
    fn many_panels_share_the_room_there_is() {
        let mut panels = Panels::default();
        for by in ["a", "b", "c"] {
            panels.show(by, by, panel(r#"{"blocks":[{"type":"line"}]}"#)).unwrap();
        }
        panels.open.iter_mut().for_each(|o| o.tall = 300.0);
        let area = Rect::new(0.0, 100.0, 600.0, 500.0);
        let laid = panels.laid_out(Screen::Player, area);
        assert!(laid.iter().all(|(_, r)| r.y + r.h <= 600.0 && r.h >= HEAD), "{laid:?}");
        assert!(laid.windows(2).all(|w| w[0].1.y + w[0].1.h < w[1].1.y));
        assert_eq!(laid[0].1.h, HEAD + 300.0);
    }

    #[test]
    fn marks_go_where_they_belong_and_lights_go_out() {
        let mut panels = Panels::default();
        let marks = r#"[{"bar":3,"text":"G"},{"at":1.5,"text":"C"},{"at":9,"text":"!","place":"timeline"},{"at":2,"text":"Am","detail":"A minor","place":"over"},{"at":4,"text":"","place":"over"}]"#;
        panels.mark("a", serde_json::from_str(marks).unwrap(), |bar| bar as f32 * 2.0).unwrap();
        let beside: Vec<_> = panels.beside["a"].iter().map(|m| (m.at, m.text.as_str())).collect();
        assert_eq!(beside, [(1.5, "C"), (4.0, "G")]);
        assert_eq!(panels.on_timeline().count(), 1);
        // one over the notes stands until the next, which may be nothing
        assert_eq!((panels.over(1.9), panels.over(3.0), panels.over(4.5)), (vec![], vec![("Am", "A minor")], vec![]));
        panels.light("a", vec![60, 200], Some(10.0));
        assert_eq!((panels.lit(9.0), panels.lit(10.5)), (vec![60], vec![]));
    }
}
