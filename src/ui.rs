//! The controls, drawn and answered in one go: black on white, with thin edges,
//! and one black button at most for the thing you most likely want.
//!
//! What lies on top gets the mouse: anything floating is announced with
//! `cover` before the frame is handled, and the layers beneath it then no
//! longer notice the pointer there.

use std::collections::HashMap;

use macroquad::prelude::*;
use miniquad::CursorIcon;

use crate::keys;
use crate::motion::{settle, towards};
use crate::render::gfx::{alpha, clip, disc, fade, fill, mix, pixels_per_point, ring, rounded, shadow, stroke, Shape};
use crate::render::palette::SOFT;
use crate::render::words::{Fonts, Weight};
use crate::render::theme::theme;

/// what the mouse is doing
#[derive(Clone, Copy, Default)]
pub struct Pointer {
    pub at: Vec2,
    pub down: bool,
    /// how far to scroll, in points; positive shows what is above
    pub wheel: f32,
    /// and sideways; positive shows what is to the left
    pub aside: f32,
}

impl Pointer {
    pub fn real() -> Self {
        let busy = crate::window::has_hold();
        Pointer { at: mouse_position().into(), down: is_mouse_button_down(MouseButton::Left) && !busy, wheel: mouse_wheel().1, aside: mouse_wheel().0 }
    }
}

pub struct Ui {
    pub fonts: Fonts,
    pub mouse: Vec2,
    pub down: bool,
    /// seconds since the start
    pub time: f32,
    /// opacity of whatever is being drawn
    pub alpha: f32,
    /// how far below its place whatever floats is, while it comes in
    pub rise: f32,
    /// where the last thing that floats was drawn
    pub ground: Option<Ground>,
    /// what is drawn is on its way out, and no longer notices the mouse
    pub asleep: bool,
    dimmed: bool,
    /// seconds this frame moves things on by
    step: f32,
    /// what the mouse is on or has just left, and how lit up it still is
    lit: HashMap<Spot, (f32, bool)>,
    /// the control that was set last: where it is, what it showed, and when
    set: Option<(Vec2, f32, f32)>,
    wheel: f32,
    aside: f32,
    /// when and where the mouse went down last, and whether that was the second
    /// time in a row
    went_down: (f32, Vec2),
    twice: bool,
    /// went down this frame, and nothing has taken it yet
    pressed: bool,
    /// came up this frame, likewise
    released: bool,
    /// where the mouse last went down, and on which layer
    press: Option<(Vec2, u8)>,
    layer: u8,
    covers: Vec<(u8, Rect)>,
    clip: Option<Rect>,
    /// the slider being dragged
    active: Option<String>,
    /// the field being typed in, and whether it was there in this frame
    focus: Option<String>,
    focus_seen: bool,
    /// where its caret is in window points this frame, for the input method
    ime_at: Option<(i32, i32)>,
    /// what the window system was last told
    ime_shown: Option<(i32, i32)>,
    ime_enabled: bool,
    typed: String,
    /// the field is to be copied, and emptied as well if this is true
    copies: Option<bool>,
    erase_in: f32,
    cursor: CursorIcon,
    shown_cursor: CursorIcon,
    mouse_hidden: bool,
}

/// where something that lights up is: its layer, its corner and width, and
/// what about it lights up
type Spot = (u8, i32, i32, i32, Lights);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lights {
    Hover,
    Held,
    Playing,
    Warm,
}

/// what is laid over the window behind a card
pub fn dimness(strength: f32) -> Color {
    Color::new(0.0, 0.0, 0.0, 0.32 * strength)
}

/// what something that floats was drawn on
#[derive(Clone, Copy)]
pub struct Ground {
    pub rect: Rect,
    pub radius: f32,
    /// the window around it is darker
    pub dims: bool,
}

/// how a button stands out from the others
#[derive(Clone, Copy, PartialEq)]
pub enum Face {
    Plain,
    /// something that is on, or open
    Chosen,
    /// the one thing you most likely want
    Primary,
}

/// two clicks within this many seconds belong together
const TWICE: f32 = 0.36;
/// seconds a switch takes to go over
const GOES_OVER: f32 = 0.16;

/// how tall most buttons are
pub const BUTTON: f32 = 38.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Home,
    Back,
    Folder,
    Tiles,
    Sort,
    Fold,
    Tick,
    Tune,
    Sound,
    Keys,
    Practice,
    Look,
    Play,
    Pause,
    Close,
    Plus,
    Search,
    More,
    Pencil,
    Bin,
    Chart,
    Outward,
    /// an arrow into a tray
    Fetch,
    /// four corners, for the whole screen
    Whole,
    Record,
    /// two eighths
    Note,
    /// notes as bars, lying in time
    Roll,
    /// less of something
    Minus,
    /// an arrow that turns back, and one that goes on
    Undo,
    Redo,
    /// round and round
    Loop,
    /// back to the start
    Start,
    /// a panel at the side of a page
    Panel,
    /// one sheet over another
    Copy,
    /// the other way than back
    Forth,
    /// a few notes over their keys
    Pattern,
    /// a wheel with teeth, for what is about the whole app
    Cog,
    /// the four loops on a Mac's keyboard, for keys that do things
    Keyed,
    /// a box with a lid, for what is kept
    Archive,
    /// an i in a circle
    About,
    /// a heart, for the pieces you like best
    Heart,
}

impl Icon {
    /// by the names extensions know them by
    pub fn called(name: &str) -> Option<Icon> {
        Some(match name {
            "" | "tiles" => Icon::Tiles,
            "home" => Icon::Home,
            "folder" => Icon::Folder,
            "tune" => Icon::Tune,
            "sound" => Icon::Sound,
            "keys" => Icon::Keys,
            "practice" => Icon::Practice,
            "picture" => Icon::Look,
            "play" => Icon::Play,
            "tick" => Icon::Tick,
            "plus" => Icon::Plus,
            "search" => Icon::Search,
            "pencil" => Icon::Pencil,
            "chart" => Icon::Chart,
            "note" => Icon::Note,
            "outward" => Icon::Outward,
            "fetch" => Icon::Fetch,
            _ => return None,
        })
    }
}

impl Ui {
    pub fn new(fonts: Fonts) -> Self {
        Ui {
            fonts,
            mouse: Vec2::ZERO,
            down: false,
            time: 0.0,
            alpha: 1.0,
            rise: 0.0,
            ground: None,
            asleep: false,
            dimmed: false,
            step: 0.0,
            lit: HashMap::new(),
            set: None,
            wheel: 0.0,
            aside: 0.0,
            went_down: (-1.0, Vec2::ZERO),
            twice: false,
            pressed: false,
            released: false,
            press: None,
            layer: 0,
            covers: Vec::new(),
            clip: None,
            active: None,
            focus: None,
            focus_seen: false,
            ime_at: None,
            ime_shown: None,
            // Windows starts with an input-method context associated. Until a
            // field is focused the first frame must actively disassociate it,
            // or Japanese typing would still swallow the piano keys.
            ime_enabled: true,
            typed: String::new(),
            copies: None,
            erase_in: 0.0,
            cursor: CursorIcon::Default,
            shown_cursor: CursorIcon::Default,
            mouse_hidden: false,
        }
    }

    /// `step` is what the movements of things go by, `dt` what the clock does
    pub fn begin(&mut self, dt: f32, step: f32, pointer: Pointer) {
        self.time += dt;
        self.step = step;
        self.dimmed = false;
        self.alpha = 1.0;
        self.layer = 0;
        self.covers.clear();
        self.cursor = CursorIcon::Default;
        self.pressed = pointer.down && !self.down;
        self.released = !pointer.down && self.down;
        (self.mouse, self.down, self.wheel, self.aside) = (pointer.at, pointer.down, pointer.wheel, pointer.aside);
        if self.pressed {
            self.press = None;
            let (when, at) = self.went_down;
            self.twice = self.time - when < TWICE && at.distance(self.mouse) < 5.0;
            // the third is the first of the next two
            self.went_down = (if self.twice { -1.0 } else { self.time }, self.mouse);
            // a click anywhere else puts the keyboard back
            self.focus = None;
        }
        if !self.down && !self.released {
            self.active = None;
        }

        // read even when nobody is typing, or letters played on the piano
        // would all pour into the next field
        self.typed = keys::letters();
        self.copies = None;
        self.ime_at = None;
    }

    /// put what was copied into the field being typed in
    pub fn paste(&mut self) {
        self.typed = miniquad::window::clipboard_get().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
    }

    /// copy all there is in that field, and maybe take it out of there
    pub fn copy(&mut self, cut: bool) {
        self.copies = Some(cut);
    }

    /// is the mouse on something that answers to it?
    pub fn on_something(&self) -> bool {
        self.cursor != CursorIcon::Default || self.active.is_some()
    }

    pub fn end(&mut self) {
        // The small window in which kana become kanji belongs to the system.
        // Windows and macOS have it in the window library; Linux still answers
        // these calls as a no-op, so this is already right where it gains it.
        // While no field is focused, piano keys must not go into it.
        let wanted = if self.focus.is_some() { self.ime_at } else { None };
        if wanted.is_some() != self.ime_enabled {
            miniquad::window::set_ime_enabled(wanted.is_some());
            self.ime_enabled = wanted.is_some();
        }
        if wanted != self.ime_shown {
            if let Some((x, y)) = wanted {
                miniquad::window::set_ime_position(x, y);
            }
            self.ime_shown = wanted;
        }

        // whatever wasn't drawn is forgotten
        self.lit.retain(|_, (_, seen)| std::mem::take(seen));
        // a field that is gone would keep the keyboard to itself
        if !std::mem::take(&mut self.focus_seen) {
            self.focus = None;
        }
        if self.cursor != self.shown_cursor {
            miniquad::window::set_mouse_cursor(self.cursor);
            self.shown_cursor = self.cursor;
        }
    }

    /// Take the arrow away, or give it back. The system counts how often it
    /// is asked, so it only is when something changes.
    pub fn hide_mouse(&mut self, hide: bool) {
        if std::mem::replace(&mut self.mouse_hidden, hide) != hide {
            show_mouse(!hide);
        }
    }

    // ---- who gets the mouse ----

    /// something floats over `rect` this frame; only its own layer and those
    /// above it notice the mouse there
    pub fn cover(&mut self, layer: u8, rect: Rect) {
        self.covers.push((layer, rect));
    }

    /// draw and answer from now on as this layer
    pub fn on_layer(&mut self, layer: u8) {
        self.layer = layer;
    }

    pub fn hovering(&self, rect: Rect) -> bool {
        rect.contains(self.mouse)
            && !self.asleep
            && self.active.is_none()
            && self.clip.is_none_or(|c| c.contains(self.mouse))
            && !self.covers.iter().any(|(layer, r)| *layer > self.layer && r.contains(self.mouse))
    }

    /// the mouse went down here, just now
    pub fn pressed(&mut self, rect: Rect) -> bool {
        let yes = self.pressed && self.hovering(rect);
        if yes {
            self.pressed = false;
            self.press = Some((self.mouse, self.layer));
        }
        yes
    }

    /// pressed and let go in the same place
    pub fn clicked(&mut self, rect: Rect) -> bool {
        if !self.hovering(rect) {
            return false;
        }
        self.cursor = CursorIcon::Pointer;
        if self.pressed {
            self.press = Some((self.mouse, self.layer));
        }
        let yes = self.released && self.press.is_some_and(|(at, layer)| layer == self.layer && rect.contains(at));
        if yes {
            self.released = false;
        }
        yes
    }

    /// Take hold of something in here, until the button comes up. True on the
    /// frame that happens.
    pub fn grab(&mut self, id: &str, rect: Rect) -> bool {
        let yes = self.pressed(rect);
        if yes {
            self.active = Some(id.to_string());
        }
        yes
    }

    /// is that still held? On the frame it is let go too, with `down` false
    pub fn holds(&self, id: &str) -> bool {
        self.active.as_deref() == Some(id)
    }

    /// was the mouse pressed for the second time in a row just now?
    pub fn twice(&self) -> bool {
        self.twice
    }

    /// what the arrow looks like here
    pub fn point(&mut self, cursor: CursorIcon) {
        self.cursor = cursor;
    }

    /// did the wheel turn, or a finger slide, this frame?
    pub fn scrolled(&self) -> bool {
        self.wheel != 0.0
    }

    /// is a text field taking the keyboard?
    pub fn typing(&self) -> bool {
        self.focus.is_some()
    }

    pub fn stop_typing(&mut self) {
        self.focus = None;
    }

    // ---- words ----

    /// black, or as much of it as `strength` says; `SOFT` for quieter words
    pub fn ink(&self, strength: f32) -> Color {
        alpha(theme().ink, strength * self.alpha)
    }

    /// any other colour, as seen as the rest of what is being drawn
    pub fn tone(&self, color: Color) -> Color {
        fade(color, self.alpha)
    }

    /// `y` is the line the letters stand on
    pub fn text(&self, text: &str, x: f32, y: f32, size: f32, weight: Weight, strength: f32) -> f32 {
        self.fonts.draw(text, x, y, size, weight, self.ink(strength))
    }

    pub fn text_right(&self, text: &str, right: f32, y: f32, size: f32, weight: Weight, strength: f32) {
        self.text(text, right - self.fonts.width(text, size, weight), y, size, weight, strength);
    }

    pub fn centred(&self, text: &str, cx: f32, cy: f32, size: f32, weight: Weight, strength: f32) {
        self.fonts.centred(text, cx, cy, size, weight, self.ink(strength));
    }

    /// as many lines as it takes; returns where the next thing can go
    pub fn paragraph(&self, text: &str, x: f32, y: f32, room: f32, size: f32, strength: f32) -> f32 {
        let step = crate::i18n::line_step(size);
        let lines = self.fonts.wrap(text, size, Weight::Regular, room);
        for (i, line) in lines.iter().enumerate() {
            self.text(line, x, y + size + i as f32 * step, size, Weight::Regular, strength);
        }
        y + lines.len() as f32 * step + size * 0.3
    }

    // ---- what moves ----

    /// how far the wheel was turned this frame
    pub fn wheel(&self) -> f32 {
        self.wheel
    }

    /// and how far sideways
    pub fn aside(&self) -> f32 {
        self.aside
    }

    /// seconds this frame moves things on by
    pub fn step(&self) -> f32 {
        self.step
    }

    /// Something is on, or no longer: 0 if it is dark, 1 if it is lit. It
    /// lights up at once and goes out a little slower.
    pub fn glow(&mut self, rect: Rect, what: Lights, on: bool) -> f32 {
        let spot = (self.layer, rect.x.round() as i32, rect.y.round() as i32, rect.w.round() as i32, what);
        let (light, seen) = self.lit.entry(spot).or_default();
        *light = towards(*light, on as u8 as f32, self.step, if on { 30.0 } else { 15.0 });
        *seen = true;
        *light
    }

    /// how lit up something is that the mouse can be on
    pub fn hover(&mut self, rect: Rect) -> f32 {
        let on = self.hovering(rect);
        self.glow(rect, Lights::Hover, on)
    }

    /// is the mouse down on it?
    fn held(&self, rect: Rect) -> bool {
        self.down && self.hovering(rect) && self.press.is_some_and(|(at, layer)| layer == self.layer && rect.contains(at))
    }

    /// The control at `rect` shows `now`, or something on the way there from
    /// what it showed until it was clicked
    fn going_over(&self, rect: Rect, now: f32) -> f32 {
        match self.set {
            Some((at, from, when)) if at.distance(rect.point()) < 1.0 => {
                let quick = self.step > 1.0;
                from + (now - from) * if quick { 1.0 } else { settle((self.time - when) / GOES_OVER) }
            }
            _ => now,
        }
    }

    // ---- buttons ----

    /// The ground of a button and the colour of what is on it. `black` is how
    /// far it is from a plain button to a black one.
    fn face(&mut self, rect: Rect, chosen: bool, black: f32, radius: f32) -> Color {
        let (hover, held) = (self.hover(rect), self.held(rect));
        let shape = Shape::new(rect, radius);
        let dark = if held { theme().ink_held } else { mix(theme().ink, theme().ink_lit, hover) };
        if black >= 1.0 {
            shape.fill(self.tone(dark));
            return self.tone(theme().page);
        }
        shadow(Rect::new(rect.x, rect.y + 1.0, rect.w, rect.h), radius, 4.0, Color::new(0.0, 0.0, 0.0, 0.07 * self.alpha));
        let light = if chosen || held { theme().chosen } else { mix(theme().page, theme().panel, hover) };
        shape.fill(self.tone(mix(light, dark, black)));
        shape.outline(1.0, self.tone(mix(theme().edge, dark, black)));
        // never between the two: half way it would be as grey as the button
        self.tone(if black < 0.5 { theme().ink } else { theme().page })
    }

    pub fn button_width(&self, icon: Option<Icon>, label: &str) -> f32 {
        let words = self.fonts.width(label, 14.0, Weight::Medium);
        match (icon, label) {
            (Some(_), "") => BUTTON,
            (Some(_), _) => 13.0 + 16.0 + 8.0 + words + 15.0,
            (None, _) => words + 32.0,
        }
        .ceil()
    }

    pub fn button(&mut self, rect: Rect, icon: Option<Icon>, label: &str, face: Face) -> bool {
        // a thin edge must sit on whole points, or it goes grey and soft
        let rect = Rect::new(rect.x.round(), rect.y.round(), rect.w.round(), rect.h.round());
        self.button_between(rect, icon, label, face == Face::Chosen, (face == Face::Primary) as u8 as f32)
    }

    fn button_between(&mut self, rect: Rect, icon: Option<Icon>, label: &str, chosen: bool, black: f32) -> bool {
        let ink = self.face(rect, chosen, black, 10.0);
        let room = rect.w - if icon.is_some() { 24.0 } else { 0.0 } - 16.0;
        let label = if self.fonts.width(label, 14.0, Weight::Medium) > room { self.fonts.fit(label, 14.0, Weight::Medium, room) } else { label.to_string() };
        let words = self.fonts.width(&label, 14.0, Weight::Medium);
        let mark = if icon.is_some() { 16.0 } else { 0.0 };
        let gap = if icon.is_some() && !label.is_empty() { 8.0 } else { 0.0 };
        let x = rect.x + (rect.w - mark - gap - words) / 2.0;
        let cy = rect.y + rect.h / 2.0;
        if let Some(icon) = icon {
            draw_icon(icon, x + 8.0, cy, if label.is_empty() { 18.0 } else { 16.0 }, ink);
        }
        self.fonts.draw(&label, x + mark + gap, cy + 5.0, 14.0, Weight::Medium, ink);
        self.clicked(rect)
    }

    /// nothing but an icon, with no edge until the mouse is on it
    pub fn icon(&mut self, cx: f32, cy: f32, icon: Icon) -> bool {
        self.small(cx, cy, |x, y, color| draw_icon(icon, x, y, 18.0, color))
    }

    /// Two chevrons that push something out of the way or pull it back. They
    /// point left at `points` 1 and right at -1, and turn over in between.
    pub fn chevrons(&mut self, cx: f32, cy: f32, points: f32) -> bool {
        self.small(cx, cy, |x, y, color| {
            for apart in [-2.8, 2.8] {
                let (tip, ends) = (x + apart - 2.8 * points, x + apart + 2.8 * points);
                stroke(&[vec2(ends, y - 5.6), vec2(tip, y), vec2(ends, y + 5.6)], false, 1.4, color);
            }
        })
    }

    /// something small to press, with a square around it under the mouse
    fn small(&mut self, cx: f32, cy: f32, draw: impl FnOnce(f32, f32, Color)) -> bool {
        let rect = Rect::new((cx - 17.0).round(), (cy - 17.0).round(), 34.0, 34.0);
        let hover = self.hover(rect);
        if hover > 0.0 {
            Shape::new(rect, 9.0).fill(self.ink(if self.held(rect) { 0.12 } else { 0.07 * hover }));
        }
        draw(rect.x + 17.0, rect.y + 17.0, self.ink(SOFT + (1.0 - SOFT) * hover));
        self.clicked(rect)
    }

    pub fn play_button(&mut self, cx: f32, cy: f32, r: f32, playing: bool) -> bool {
        let rect = Rect::new(cx - r, cy - r, r * 2.0, r * 2.0);
        let (hover, held) = (self.hover(rect), self.held(rect));
        // it gives a little under the finger
        let r = r * (1.0 - 0.06 * self.glow(rect, Lights::Held, held));
        disc(cx, cy, r, self.tone(mix(theme().ink, theme().ink_lit, hover)));
        let playing = self.glow(rect, Lights::Playing, playing);
        for (icon, there) in [(Icon::Play, 1.0 - playing), (Icon::Pause, playing)] {
            if there > 0.0 {
                draw_icon(icon, cx, cy, r * 0.78 * (0.6 + 0.4 * there), self.tone(alpha(theme().page, there * there)));
            }
        }
        self.clicked(rect)
    }

    /// one of a few, side by side
    pub fn segments(&mut self, rect: Rect, options: &[&str], current: usize) -> Option<usize> {
        Shape::new(rect, 10.0).fill(self.tone(theme().chosen));
        let w = (rect.w - 6.0) / options.len() as f32;
        let widest = options.iter().map(|o| self.fonts.width(o, 14.0, Weight::Medium)).fold(1.0, f32::max);
        let size = 14.0 * ((w - 8.0) / widest).min(1.0);
        let cell = |i: f32| Rect::new(rect.x + 3.0 + w * i, rect.y + 3.0, w, rect.h - 6.0);
        // the white cell slides to what is chosen
        let at = self.going_over(rect, current as f32);
        if current < options.len() {
            let cell = cell(at);
            shadow(Rect::new(cell.x, cell.y + 1.0, cell.w, cell.h), 8.0, 5.0, Color::new(0.0, 0.0, 0.0, 0.16 * self.alpha));
            // in the dark it is what is nearer that is lighter
            Shape::new(cell, 8.0).fill(self.tone(if theme().is_dark() { theme().idle } else { theme().page }));
        }
        let mut chosen = None;
        for (i, option) in options.iter().enumerate() {
            let cell = cell(i as f32);
            let under = if current < options.len() { (1.0 - (at - i as f32).abs()).max(0.0) } else { 0.0 };
            let strength = SOFT + (1.0 - SOFT) * under.max(self.hover(cell));
            self.centred(option, cell.x + cell.w / 2.0, cell.y + cell.h / 2.0, size, Weight::Medium, strength);
            if self.clicked(cell) && i != current {
                chosen = Some(i);
            }
        }
        if chosen.is_some() && current < options.len() {
            self.set = Some((rect.point(), at, self.time));
        }
        chosen
    }

    /// one of several, two to a row; see `choices_height`
    pub fn choices(&mut self, x: f32, y: f32, w: f32, options: &[&str], current: usize) -> Option<usize> {
        let cell_w = (w - 8.0) / 2.0;
        let place = Rect::new(x, y, w, 0.0);
        // black goes from the last choice to this one
        let (before, over) = match self.set {
            Some((at, from, _)) if at.distance(place.point()) < 1.0 => (from as usize, (self.going_over(place, current as f32) - from) / (current as f32 - from)),
            _ => (current, 1.0),
        };
        let mut chosen = None;
        for (i, option) in options.iter().enumerate() {
            let cell = Rect::new(x + (i % 2) as f32 * (cell_w + 8.0), y + (i / 2) as f32 * 44.0, cell_w, 36.0);
            let black = if before == current || over.is_nan() { (i == current) as u8 as f32 } else if i == current { over } else if i == before { 1.0 - over } else { 0.0 };
            let cell = Rect::new(cell.x.round(), cell.y.round(), cell.w.round(), cell.h);
            if self.button_between(cell, None, option, false, black) && i != current {
                chosen = Some(i);
            }
        }
        if chosen.is_some() {
            self.set = Some((place.point(), current as f32, self.time));
        }
        chosen
    }

    pub fn choices_height(options: usize) -> f32 {
        options.div_ceil(2) as f32 * 44.0 - 8.0
    }

    /// a line of words with a switch at its end; the whole line can be clicked
    pub fn switch(&mut self, rect: Rect, label: &str, on: bool) -> bool {
        let cy = (rect.y + rect.h / 2.0).round();
        let label = self.fonts.fit(label, 14.0, Weight::Regular, (rect.w - 56.0).max(0.0));
        self.text(&label, rect.x, cy + 5.0, 14.0, Weight::Regular, 1.0);
        let track = Rect::new((rect.x + rect.w - 40.0).round(), cy - 12.0, 40.0, 24.0);
        let shape = Shape::new(track, 12.0);
        // on is black, off is white with a dark knob: never two greys
        let over = self.going_over(track, on as u8 as f32);
        let (grey, hover) = (mix(theme().page, theme().ink, 0.5), self.hover(rect));
        shape.fill(self.tone(mix(mix(theme().page, theme().panel, hover), theme().ink, over)));
        shape.outline(1.5, self.tone(mix(grey, theme().ink, over)));
        disc(track.x + 12.0 + 16.0 * over, cy, 7.0 + 2.0 * over, self.tone(mix(grey, theme().page, over)));
        let clicked = self.clicked(rect);
        if clicked {
            self.set = Some((track.point(), over, self.time));
        }
        clicked
    }

    // ---- sliders ----

    /// Follow the mouse along `rect` from the moment it is pressed there.
    /// Gives how far along it is, 0..1, for as long as it is held
    pub fn drag(&mut self, id: &str, rect: Rect, slack: f32) -> Option<f32> {
        let reach = Rect::new(rect.x - slack, rect.y - slack, rect.w + slack * 2.0, rect.h + slack * 2.0);
        if self.pressed(reach) {
            self.active = Some(id.to_string());
        }
        let held = self.active.as_deref() == Some(id);
        if held || self.hovering(reach) {
            self.cursor = CursorIcon::Pointer;
        }
        (held && self.down).then(|| ((self.mouse.x - rect.x) / rect.w).clamp(0.0, 1.0))
    }

    /// a line to drag along, `cy` its middle; `value` and the answer are 0..1
    pub fn slider(&mut self, id: &str, x: f32, cy: f32, w: f32, value: f32) -> Option<f32> {
        let track = Rect::new(x + 9.0, cy - 2.0, w - 18.0, 4.0);
        let moved = self.drag(id, track, 12.0);
        let knob = track.x + track.w * moved.unwrap_or(value).clamp(0.0, 1.0);
        Shape::new(Rect::new(x, track.y, w, 4.0), 2.0).fill(self.tone(theme().edge));
        Shape::new(Rect::new(x, track.y, knob - x, 4.0), 2.0).fill(self.ink(1.0));
        let held = self.active.as_deref() == Some(id);
        disc(knob, cy, 8.0 + 2.0 * self.glow(track, Lights::Held, held), self.ink(1.0));
        moved
    }

    // ---- typing ----

    /// start typing in a field without a click
    pub fn type_in(&mut self, id: &str) {
        // the field itself may only be drawn from the next frame on
        (self.focus, self.focus_seen) = (Some(id.to_string()), true);
    }

    /// is this the field being typed in?
    pub fn types_in(&self, id: &str) -> bool {
        self.focus.as_deref() == Some(id)
    }

    pub fn text_field(&mut self, id: &str, rect: Rect, value: &mut String, placeholder: &str, icon: Option<Icon>) {
        self.field(id, rect, value, placeholder, icon, 10.0);
    }

    /// a field to look for something with, round at both ends
    pub fn search_field(&mut self, id: &str, rect: Rect, value: &mut String, placeholder: &str) {
        self.field(id, rect, value, placeholder, Some(Icon::Search), rect.h / 2.0);
    }

    fn field(&mut self, id: &str, rect: Rect, value: &mut String, placeholder: &str, icon: Option<Icon>, radius: f32) {
        let hover = self.hovering(rect);
        if self.pressed(rect) {
            self.focus = Some(id.to_string());
        }
        let focused = self.types_in(id);
        self.focus_seen |= focused;
        let shape = Shape::new(rect, radius);
        shape.fill(self.tone(theme().page));
        shape.outline(if focused { 1.5 } else { 1.0 }, if focused { self.ink(1.0) } else if hover { self.ink(0.3) } else { self.tone(theme().edge) });
        if hover {
            self.cursor = CursorIcon::Text;
        }

        if focused {
            value.push_str(&self.typed);
            if let Some(cut) = self.copies.take().filter(|_| !value.is_empty()) {
                miniquad::window::clipboard_set(value);
                if cut {
                    value.clear();
                }
            }
            // the first letter goes at once, the rest after a moment
            let step = if keys::pressed(KeyCode::Backspace) { 0.4 } else { 0.05 };
            if keys::down(KeyCode::Backspace) && (step == 0.4 || self.time > self.erase_in) {
                self.erase_in = self.time + step;
                if keys::down(KeyCode::LeftSuper) || keys::down(KeyCode::RightSuper) { value.clear() } else { value.pop(); }
            }
            if keys::pressed(KeyCode::Escape) || keys::pressed(KeyCode::Enter) {
                self.focus = None;
            }
        }

        let cy = rect.y + rect.h / 2.0;
        let mut x = rect.x + 14.0;
        if let Some(icon) = icon {
            draw_icon(icon, x + 8.0, cy, 17.0, self.ink(SOFT));
            x += 27.0;
        }
        let room = rect.x + rect.w - x - if value.is_empty() { 12.0 } else { 38.0 };
        // the end of a long search matters more than its start
        let preedit = if focused { miniquad::window::ime_preedit().unwrap_or_default() } else { String::new() };
        let mut pre_shown = preedit.as_str();
        let mut pre_width = self.fonts.width(pre_shown, 14.0, Weight::Regular);
        let mut shown = value.as_str();
        while self.fonts.width(shown, 14.0, Weight::Regular) + pre_width > room {
            if shown.is_empty() {
                if pre_shown.is_empty() {
                    break;
                }
                let mut rest = pre_shown.chars();
                rest.next();
                pre_shown = rest.as_str();
                pre_width = self.fonts.width(pre_shown, 14.0, Weight::Regular);
            } else {
                let mut rest = shown.chars();
                rest.next();
                shown = rest.as_str();
            }
        }
        let mut w = self.text(shown, x, cy + 5.0, 14.0, Weight::Regular, 1.0);
        if !pre_shown.is_empty() {
            // Cocoa does not draw the composition for a custom view. Show it
            // where it will be committed, with the same kind of underline an
            // ordinary text box gives it.
            self.text(pre_shown, x + w, cy + 5.0, 14.0, Weight::Regular, 1.0);
            draw_rectangle(x + w, cy + 7.0, pre_width, 1.0, self.ink(0.55));
            w += pre_width;
        }
        if value.is_empty() && preedit.is_empty() {
            self.text(placeholder, x, cy + 5.0, 14.0, Weight::Regular, SOFT);
        } else if !value.is_empty() {
            let clear = Rect::new(rect.x + rect.w - 36.0, rect.y, 36.0, rect.h);
            draw_icon(Icon::Close, clear.x + 18.0, cy, 14.0, self.ink(if self.hovering(clear) { 1.0 } else { SOFT }));
            if self.clicked(clear) {
                value.clear();
            }
        }
        if focused {
            let scale = pixels_per_point();
            self.ime_at = Some((((x + w + 4.0) * scale).round() as i32, ((rect.y + rect.h + 4.0) * scale).round() as i32));
        }
        if focused && self.time.fract() < 0.55 {
            draw_rectangle(x + w + 1.0, cy - 9.0, 1.5, 18.0, self.ink(1.0));
        }
    }

    /// a few words under what the mouse is on, `cx` its middle
    pub fn tip(&self, text: &str, cx: f32, y: f32, sw: f32) {
        let w = self.fonts.width(text, 13.0, Weight::Medium) + 22.0;
        let x = (cx - w / 2.0).clamp(8.0, (sw - w - 8.0).max(8.0)).round();
        fill(x, y, w, 28.0, 8.0, theme().ink);
        self.fonts.centred(text, x + w / 2.0, y + 14.0, 13.0, Weight::Medium, theme().page);
    }

    // ---- floating things ----

    /// the window grows dark behind what floats next
    pub fn dim(&mut self, sw: f32, sh: f32) {
        draw_rectangle(0.0, 0.0, sw, sh, dimness(1.0));
        self.dimmed = true;
    }

    pub fn sheet_shadow(&self, rect: Rect, radius: f32) {
        let dark = |a: f32| Color::new(0.0, 0.0, 0.0, a * self.alpha);
        shadow(Rect::new(rect.x, rect.y + 12.0, rect.w, rect.h), radius, 48.0, dark(0.16));
        shadow(Rect::new(rect.x, rect.y + 2.0, rect.w, rect.h), radius, 8.0, dark(0.08));
    }

    /// the ground of a panel, a menu or a card
    pub fn sheet(&mut self, rect: Rect, radius: f32) {
        self.ground = Some(Ground { rect, radius, dims: std::mem::take(&mut self.dimmed) });
        self.sheet_shadow(rect, radius);
        let shape = Shape::new(rect, radius);
        shape.fill(self.tone(theme().page));
        shape.outline(1.0, self.tone(theme().edge));
    }

    /// where a short message goes, and its lines
    fn toast_place(&self, text: &str, button: &str, cx: f32, foot: f32, room: f32) -> (Rect, Vec<String>) {
        let beside = if button.is_empty() { 0.0 } else { self.fonts.width(button, 14.0, Weight::Semi) + 40.0 };
        let lines = self.fonts.wrap(text, 14.0, Weight::Medium, (room - 80.0 - beside).min(520.0));
        let w = lines.iter().map(|l| self.fonts.width(l, 14.0, Weight::Medium)).fold(0.0, f32::max) + 36.0 + beside;
        let h = lines.len() as f32 * 21.0 + 21.0;
        (Rect::new((cx - w / 2.0).round(), foot - h, w, h), lines)
    }

    /// before anything answers the mouse: a message with a button comes first
    pub fn announce_toast(&mut self, layer: u8, text: &str, button: &str, cx: f32, foot: f32, room: f32) {
        if !button.is_empty() {
            let (rect, _) = self.toast_place(text, button, cx, foot, room);
            self.cover(layer, rect);
        }
    }

    /// A short message, centred on `cx` with its foot at `foot`, and perhaps a
    /// button in it. It has been there for `age` seconds and stays for `left`
    /// more. True if the button was pressed.
    pub fn toast(&mut self, text: &str, button: &str, (age, left): (f32, f32), cx: f32, foot: f32, room: f32) -> bool {
        let there = if self.step > 1.0 { 1.0 } else { settle(age / 0.22) };
        let strength = there * (left / 0.4).min(1.0);
        let (rect, lines) = self.toast_place(text, button, cx, foot + ((1.0 - there) * 12.0).round(), room);
        self.alpha = strength;
        shadow(Rect::new(rect.x, rect.y + 6.0, rect.w, rect.h), 12.0, 28.0, Color::new(0.0, 0.0, 0.0, 0.25 * strength));
        fill(rect.x, rect.y, rect.w, rect.h, 12.0, self.ink(1.0));
        let beside = if button.is_empty() { 0.0 } else { self.fonts.width(button, 14.0, Weight::Semi) + 40.0 };
        for (i, line) in lines.iter().enumerate() {
            self.fonts.centred(line, rect.x + (rect.w - beside) / 2.0, rect.y + 21.0 + i as f32 * 21.0, 14.0, Weight::Medium, self.tone(theme().page));
        }
        let mut pressed = false;
        if !button.is_empty() {
            let place = Rect::new(rect.x + rect.w - beside + 4.0, rect.y + rect.h / 2.0 - 15.0, beside - 10.0, 30.0);
            let hover = self.hover(place);
            fill(place.x, place.y, place.w, place.h, 8.0, self.tone(mix(theme().ink_lit, mix(theme().ink_lit, theme().page, 0.14), hover)));
            self.fonts.centred(button, place.x + place.w / 2.0, place.y + 15.0, 14.0, Weight::Semi, self.tone(theme().page));
            pressed = self.clicked(place);
        }
        self.alpha = 1.0;
        pressed
    }
}

/// something taller than the space it has
#[derive(Default)]
pub struct Scroll {
    at: f32,
    /// how tall the contents turned out last time
    pub height: f32,
}

impl Scroll {
    /// clip to `view` and say where the contents begin
    pub fn begin(&mut self, ui: &mut Ui, view: Rect) -> f32 {
        if ui.hovering(view) {
            self.at -= ui.wheel;
        }
        self.at = self.at.min(self.height - view.h).max(0.0);
        ui.clip = Some(view);
        clip(ui.clip);
        view.y - self.at
    }

    /// from the next time on, what was drawn here is in the middle of the view
    pub fn bring(&mut self, view: Rect, what: Rect) {
        self.at += what.y + what.h / 2.0 - view.y - view.h / 2.0;
    }

    /// `foot` is where the contents ended
    pub fn end(&mut self, ui: &mut Ui, view: Rect, foot: f32) {
        self.height = foot - (view.y - self.at);
        ui.clip = None;
        clip(None);
        if self.height > view.h + 1.0 {
            let tall = (view.h * view.h / self.height).max(32.0);
            let y = view.y + (view.h - tall) * self.at / (self.height - view.h);
            fill(view.x + view.w - 7.0, y, 4.0, tall, 2.0, ui.ink(0.22));
        }
    }
}

/// the outline of a heart on the grid of the icons
fn heart() -> impl Iterator<Item = (f32, f32)> {
    (0..40).map(|i| i as f32 / 40.0 * std::f32::consts::TAU).map(|a| {
        let up = 13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos();
        (12.0 + 16.0 * a.sin().powi(3) * 0.53, 11.4 - up * 0.53)
    })
}

/// a heart that is full: this one you like
pub fn draw_heart(cx: f32, cy: f32, size: f32, color: Color) {
    let k = size / 24.0;
    let around: Vec<Vec2> = heart().map(|(x, y)| vec2(cx + (x - 12.0) * k, cy + (y - 12.0) * k)).collect();
    // it is hollow at the top, so the fan spreads from below that
    let middle = vec2(cx, cy);
    for pair in around.windows(2) {
        draw_triangle(middle, pair[0], pair[1], color);
    }
    draw_triangle(middle, around[around.len() - 1], around[0], color);
    stroke(&around, true, (1.0 * k).max(1.0), color);
}

/// an icon drawn on a 24 by 24 grid, scaled to `size` around its middle
pub fn draw_icon(icon: Icon, cx: f32, cy: f32, size: f32, color: Color) {
    let k = size / 24.0;
    let to = |(x, y): (f32, f32)| vec2(cx + (x - 12.0) * k, cy + (y - 12.0) * k);
    let path = |points: &[(f32, f32)], closed: bool, radius: f32, width: f32, color: Color| {
        let points: Vec<Vec2> = points.iter().map(|p| to(*p)).collect();
        stroke(&if radius > 0.0 { rounded(&points, closed, radius * k) } else { points }, closed, (width * k).max(1.2), color);
    };
    match icon {
        Icon::Home => {
            path(&[(4.0, 11.0), (12.0, 4.5), (20.0, 11.0), (20.0, 20.0), (4.0, 20.0)], true, 1.8, 1.6, color);
            path(&[(9.5, 20.0), (9.5, 14.0), (14.5, 14.0), (14.5, 20.0)], false, 0.6, 1.6, color);
        }
        Icon::Back => path(&[(14.5, 5.5), (8.0, 12.0), (14.5, 18.5)], false, 0.0, 1.9, color),
        Icon::Tiles => {
            for (x, y) in [(4.0, 4.0), (4.0, 13.5), (13.5, 13.5)] {
                path(&[(x, y), (x + 6.5, y), (x + 6.5, y + 6.5), (x, y + 6.5)], true, 1.6, 1.7, color);
            }
            path(&[(16.75, 4.0), (16.75, 10.5)], false, 0.0, 1.7, color);
            path(&[(13.5, 7.25), (20.0, 7.25)], false, 0.0, 1.7, color);
        }
        Icon::Sort => path(&[(7.0, 9.5), (12.0, 14.5), (17.0, 9.5)], false, 0.0, 1.9, color),
        Icon::Fold => path(&[(7.0, 14.5), (12.0, 9.5), (17.0, 14.5)], false, 0.0, 1.9, color),
        Icon::Tick => path(&[(5.0, 12.5), (10.0, 17.5), (19.5, 7.0)], false, 0.0, 1.9, color),
        Icon::Folder => path(&[(3.5, 5.5), (9.3, 5.5), (11.5, 8.0), (20.5, 8.0), (20.5, 19.0), (3.5, 19.0)], true, 1.8, 1.6, color),
        Icon::Tune => {
            for (y, knob) in [(7.0, 15.5), (17.0, 8.5)] {
                path(&[(3.5, y), (knob - 2.7, y)], false, 0.0, 1.7, color);
                path(&[(knob + 2.7, y), (20.5, y)], false, 0.0, 1.7, color);
                let at = to((knob, y));
                ring(at.x, at.y, 2.7 * k, (1.7 * k).max(1.2), color);
            }
        }
        Icon::Sound => {
            path(&[(3.5, 9.5), (7.0, 9.5), (11.5, 5.5), (11.5, 18.5), (7.0, 14.5), (3.5, 14.5)], true, 0.8, 1.6, color);
            for (r, wide) in [(4.0f32, 0.85f32), (7.8, 0.8)] {
                let arc: Vec<Vec2> = (0..=10).map(|i| (i as f32 / 5.0 - 1.0) * wide).map(|a| to((12.0 + r * a.cos(), 12.0 + r * a.sin()))).collect();
                stroke(&arc, false, (1.6 * k).max(1.2), color);
            }
        }
        Icon::Keys => {
            path(&[(3.5, 5.0), (20.5, 5.0), (20.5, 19.0), (3.5, 19.0)], true, 1.8, 1.6, color);
            for x in [9.2, 14.8] {
                path(&[(x, 13.0), (x, 19.0)], false, 0.0, 1.4, color);
                let p = to((x - 1.5, 5.0));
                fill(p.x, p.y, 3.0 * k, 8.4 * k, 0.6 * k, color);
            }
        }
        Icon::Practice => {
            // a metronome, mid-swing
            path(&[(9.0, 3.5), (15.0, 3.5), (19.0, 20.5), (5.0, 20.5)], true, 1.6, 1.6, color);
            path(&[(12.0, 16.0), (18.5, 6.0)], false, 0.0, 1.6, color);
            path(&[(6.6, 16.0), (17.4, 16.0)], false, 0.0, 1.6, color);
        }
        Icon::Look => {
            path(&[(3.0, 4.5), (21.0, 4.5), (21.0, 19.5), (3.0, 19.5)], true, 3.0, 1.6, color);
            path(&[(3.5, 16.5), (8.5, 11.5), (12.7, 15.7), (15.5, 13.0), (20.5, 17.6)], false, 0.5, 1.6, color);
            let sun = to((15.8, 9.0));
            ring(sun.x, sun.y, 2.2 * k, (1.5 * k).max(1.0), color);
        }
        Icon::Play => {
            let corners = [(7.5, 4.0), (20.5, 12.0), (7.5, 20.0)].map(to);
            draw_triangle(corners[0], corners[1], corners[2], color);
        }
        Icon::Pause => {
            for x in [6.5, 14.0] {
                let p = to((x, 4.5));
                fill(p.x, p.y, 3.8 * k, 15.0 * k, k, color);
            }
        }
        Icon::Close => {
            path(&[(5.5, 5.5), (18.5, 18.5)], false, 0.0, 1.9, color);
            path(&[(18.5, 5.5), (5.5, 18.5)], false, 0.0, 1.9, color);
        }
        Icon::Plus => {
            path(&[(12.0, 5.0), (12.0, 19.0)], false, 0.0, 1.9, color);
            path(&[(5.0, 12.0), (19.0, 12.0)], false, 0.0, 1.9, color);
        }
        Icon::More => {
            for x in [5.0, 12.0, 19.0] {
                let p = to((x, 12.0));
                disc(p.x, p.y, 1.9 * k, color);
            }
        }
        Icon::Pencil => {
            path(&[(4.5, 19.5), (5.6, 15.0), (16.2, 4.4), (19.6, 7.8), (9.0, 18.4)], true, 0.8, 1.6, color);
            path(&[(13.6, 7.0), (17.0, 10.4)], false, 0.0, 1.6, color);
        }
        Icon::Bin => {
            path(&[(4.5, 7.0), (19.5, 7.0)], false, 0.0, 1.6, color);
            path(&[(9.0, 6.8), (9.6, 4.0), (14.4, 4.0), (15.0, 6.8)], false, 0.6, 1.6, color);
            path(&[(6.4, 7.2), (7.4, 20.0), (16.6, 20.0), (17.6, 7.2)], false, 1.6, 1.6, color);
        }
        Icon::Record => {
            ring(cx, cy, 8.2 * k, (1.6 * k).max(1.2), color);
            disc(cx, cy, 3.6 * k, color);
        }
        Icon::Note => {
            path(&[(9.0, 17.5), (9.0, 5.5), (19.0, 3.8), (19.0, 15.8)], false, 0.6, 1.7, color);
            for (x, y) in [(6.4, 17.5), (16.4, 15.8)] {
                let head = to((x, y));
                ring(head.x, head.y, 2.7 * k, (1.7 * k).max(1.2), color);
            }
        }
        Icon::Roll => {
            path(&[(3.5, 4.5), (20.5, 4.5), (20.5, 19.5), (3.5, 19.5)], true, 2.2, 1.6, color);
            for (from, to, y) in [(7.0, 12.0, 8.6), (10.5, 17.0, 12.0), (7.0, 10.0, 15.4)] {
                path(&[(from, y), (to, y)], false, 0.0, 1.9, color);
            }
        }
        Icon::Minus => path(&[(5.0, 12.0), (19.0, 12.0)], false, 0.0, 1.9, color),
        Icon::Undo | Icon::Redo => {
            let way = |x: f32| if icon == Icon::Undo { x } else { 24.0 - x };
            path(&[(way(8.5), 4.8), (way(4.5), 8.8), (way(8.5), 12.8)], false, 0.0, 1.7, color);
            path(&[(way(4.8), 8.8), (way(19.5), 8.8), (way(19.5), 18.8), (way(10.0), 18.8)], false, 4.6, 1.7, color);
        }
        Icon::Loop => {
            path(&[(4.0, 11.5), (4.0, 7.0), (19.5, 7.0)], false, 2.6, 1.6, color);
            path(&[(16.6, 3.8), (19.8, 7.0), (16.6, 10.2)], false, 0.0, 1.6, color);
            path(&[(20.0, 12.5), (20.0, 17.0), (4.5, 17.0)], false, 2.6, 1.6, color);
            path(&[(7.4, 13.8), (4.2, 17.0), (7.4, 20.2)], false, 0.0, 1.6, color);
        }
        Icon::Start => {
            path(&[(5.5, 5.0), (5.5, 19.0)], false, 0.0, 1.9, color);
            let corners = [(19.5, 4.8), (8.8, 12.0), (19.5, 19.2)].map(to);
            draw_triangle(corners[0], corners[1], corners[2], color);
        }
        Icon::Copy => {
            path(&[(8.5, 8.5), (20.0, 8.5), (20.0, 20.0), (8.5, 20.0)], true, 2.4, 1.6, color);
            path(&[(15.5, 5.2), (15.5, 4.0), (4.0, 4.0), (4.0, 15.5), (5.2, 15.5)], false, 2.2, 1.6, color);
        }
        Icon::Forth => path(&[(9.0, 5.0), (16.0, 12.0), (9.0, 19.0)], false, 0.0, 1.9, color),
        Icon::Pattern => {
            for (x, y, w) in [(3.5, 16.5, 5.0), (10.0, 11.5, 4.0), (15.5, 6.5, 5.0)] {
                let (a, b) = (to((x, y)), to((x + w, y + 3.6)));
                Shape::new(Rect::new(a.x, a.y, b.x - a.x, b.y - a.y), 1.6 * k).fill(color);
            }
        }
        Icon::Panel => {
            path(&[(3.5, 4.5), (20.5, 4.5), (20.5, 19.5), (3.5, 19.5)], true, 2.4, 1.6, color);
            path(&[(14.6, 4.5), (14.6, 19.5)], false, 0.0, 1.5, color);
        }
        Icon::Chart => {
            path(&[(4.0, 4.0), (4.0, 20.0), (20.5, 20.0)], false, 0.8, 1.6, color);
            path(&[(7.8, 15.5), (11.6, 11.0), (14.6, 13.4), (19.5, 7.0)], false, 0.6, 1.6, color);
        }
        Icon::Outward => {
            path(&[(10.0, 5.0), (5.0, 5.0), (5.0, 19.0), (19.0, 19.0), (19.0, 14.0)], false, 1.8, 1.6, color);
            path(&[(13.5, 4.5), (19.5, 4.5), (19.5, 10.5)], false, 0.0, 1.6, color);
            path(&[(19.0, 5.0), (11.5, 12.5)], false, 0.0, 1.6, color);
        }
        Icon::Fetch => {
            path(&[(12.0, 4.5), (12.0, 15.0)], false, 0.0, 1.6, color);
            path(&[(7.5, 10.8), (12.0, 15.3), (16.5, 10.8)], false, 0.0, 1.6, color);
            path(&[(5.0, 19.5), (19.0, 19.5)], false, 0.0, 1.6, color);
        }
        Icon::Whole => {
            for (x, y) in [(5.0, 5.0), (19.0, 5.0), (19.0, 19.0), (5.0, 19.0)] {
                let (dx, dy) = (if x < 12.0 { 5.0 } else { -5.0 }, if y < 12.0 { 5.0 } else { -5.0 });
                path(&[(x + dx, y), (x, y), (x, y + dy)], false, 1.4, 1.6, color);
            }
        }
        Icon::Cog => {
            // eight teeth, each a step out and a step back in
            let teeth: Vec<(f32, f32)> = (0..8)
                .flat_map(|i| [(-0.27, 6.7), (-0.17, 9.2), (0.17, 9.2), (0.27, 6.7)].map(|(aside, far)| (i as f32 * std::f32::consts::FRAC_PI_4 + aside, far)))
                .map(|(angle, far)| (12.0 + far * angle.sin(), 12.0 - far * angle.cos()))
                .collect();
            path(&teeth, true, 0.7, 1.5, color);
            ring(cx, cy, 2.9 * k, (1.5 * k).max(1.2), color);
        }
        Icon::Keyed => {
            for (x, y) in [(7.0f32, 7.0f32), (17.0, 7.0), (17.0, 17.0), (7.0, 17.0)] {
                // three quarters of a circle, open towards the middle
                let open = (12.0 - y).atan2(12.0 - x);
                let loop_: Vec<Vec2> = (0..=14).map(|i| open + (0.25 + i as f32 / 14.0 * 1.5) * std::f32::consts::PI).map(|a| to((x + 2.8 * a.cos(), y + 2.8 * a.sin()))).collect();
                stroke(&loop_, false, (1.6 * k).max(1.2), color);
            }
            for at in [9.8, 14.2] {
                path(&[(at, 7.0), (at, 17.0)], false, 0.0, 1.6, color);
                path(&[(7.0, at), (17.0, at)], false, 0.0, 1.6, color);
            }
        }
        Icon::Archive => {
            path(&[(3.5, 4.5), (20.5, 4.5), (20.5, 9.0), (3.5, 9.0)], true, 1.2, 1.6, color);
            path(&[(5.2, 9.2), (5.2, 19.8), (18.8, 19.8), (18.8, 9.2)], false, 1.6, 1.6, color);
            path(&[(10.0, 13.2), (14.0, 13.2)], false, 0.0, 1.6, color);
        }
        Icon::About => {
            ring(cx, cy, 8.4 * k, (1.6 * k).max(1.2), color);
            path(&[(12.0, 11.2), (12.0, 16.2)], false, 0.0, 1.7, color);
            let dot = to((12.0, 8.0));
            disc(dot.x, dot.y, 1.15 * k, color);
        }
        Icon::Heart => stroke(&heart().map(to).collect::<Vec<_>>(), true, (1.7 * k).max(1.2), color),
        Icon::Search => {
            let lens = to((10.5, 10.5));
            ring(lens.x, lens.y, 7.0 * k, (1.7 * k).max(1.2), color);
            path(&[(15.6, 15.6), (20.5, 20.5)], false, 0.0, 1.7, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_path_keeps_its_ends() {
        let path = [vec2(0.0, 0.0), vec2(10.0, 0.0), vec2(10.0, 10.0)];
        let open = rounded(&path, false, 2.0);
        assert_eq!((open[0], open[open.len() - 1]), (path[0], path[2]));
        assert!(!open.contains(&path[1]), "the corner is cut");
        assert!(open.contains(&vec2(8.0, 0.0)) && open.contains(&vec2(10.0, 2.0)));
    }
}
