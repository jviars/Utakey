//! The falling notes.

use macroquad::prelude::*;

use crate::labels::{label_for, LabelKind};
use crate::midi::{Hand, Score};
use crate::render::gfx::{alpha, fade, mix, shadow, smooth, Shape};
use crate::render::palette::{is_pale, rich, Palette, INK, LIME, LIME_EDGE};
use crate::render::piano::{is_black, KeyLight, KeyLights, PianoLayout};
use crate::render::words::{Fonts, Weight};
use crate::settings::{NoteShape, NoteStyle};

/// How the space above the keys maps time to height.
pub struct FallField {
    /// notes appear below this line, not at once but over `veil`
    pub ceiling: f32,
    pub veil: (f32, f32),
    /// points per second
    pub speed: f32,
}

const RADIUS: f32 = 6.0;
/// left open between a note and the next on the same key
const GAP: f32 = 2.0;

impl FallField {
    /// speed set so a note takes `fall_seconds` to cross the visible air —
    /// from beneath the sheet music down to the keys
    pub fn new(layout: &PianoLayout, fall_seconds: f32, ceiling: f32) -> Self {
        let visible = (layout.top - ceiling).max(100.0);
        FallField { ceiling, veil: (0.0, 40f32.min(visible * 0.2)), speed: visible / fall_seconds }
    }

    /// how much of a note shows at a height
    fn seen(&self, y: f32) -> f32 {
        smooth(self.ceiling + self.veil.0, self.ceiling + self.veil.1, y)
    }
}

/// faint lines at every C, so the eye can find its place on the keyboard
pub fn draw_octaves(layout: &PianoLayout, field: &FallField, palette: &Palette) {
    for p in (24..=108).step_by(12) {
        let rect = Rect::new(layout.x[p], field.ceiling, 1.0, layout.top - field.ceiling);
        let line = alpha(palette.line(), if palette.is_light() { 0.07 } else { 0.09 });
        Shape::new(rect, 0.0).fill_with(&stops(field), |y| fade(line, field.seen(y)));
    }
}

fn stops(field: &FallField) -> [f32; 5] {
    let (from, to) = (field.ceiling + field.veil.0, field.ceiling + field.veil.1);
    [0.0, 0.25, 0.5, 0.75, 1.0].map(|t| from + (to - from) * t)
}

/// One note in the chosen finish.
struct Bar<'a> {
    shape: Shape,
    color: Color,
    palette: &'a Palette,
    /// only its edge is drawn, to tell the hands apart when both have one colour
    hollow: bool,
    sounding: bool,
    opacity: f32,
    field: &'a FallField,
}

impl Bar<'_> {
    /// what the note is filled with
    fn body(&self) -> Color {
        match (self.sounding, self.palette.one_colour()) {
            (false, _) => self.color,
            (true, true) => LIME,
            (true, false) if self.palette.is_light() => mix(self.color, INK, 0.25),
            (true, false) => mix(self.color, WHITE, 0.42),
        }
    }

    fn draw(&self, style: NoteStyle) {
        let r = self.shape.rect;
        let body = self.body();
        let veil = stops(self.field);
        let seen = |c: Color, y: f32| fade(c, self.opacity * self.field.seen(y));
        if self.hollow && !self.sounding {
            self.shape.fill_with(&veil, |y| seen(alpha(self.palette.ground, 0.55), y));
            self.shape.outline_with(2.0, &veil, |y| seen(body, y));
            return;
        }
        match style {
            NoteStyle::Solid => self.shape.fill_with(&veil, |y| seen(body, y)),
            NoteStyle::Shaded => {
                let middle = r.y + r.h / 2.0;
                if r.y > self.field.ceiling {
                    shadow(Rect::new(r.x, r.y + 5.0, r.w, r.h), RADIUS, 14.0, seen(Color::new(0.0, 0.0, 0.0, if self.palette.is_light() { 0.16 } else { 0.28 }), middle));
                }
                let (light, dark) = (mix(body, WHITE, 0.3), mix(body, INK, 0.18));
                let bend = r.y + r.h * 0.38;
                let heights = [veil[0], veil[1], veil[2], veil[3], veil[4], bend];
                self.shape.fill_with(&heights, |y| {
                    let c = if y < bend { mix(light, body, (y - r.y) / (bend - r.y)) } else { mix(body, dark, (y - bend) / (r.y + r.h - bend)) };
                    seen(c, y)
                });
            }
            NoteStyle::Glass => {
                let fill = if self.sounding { alpha(body, 0.85) } else { alpha(rich(self.color, 0.6, 0.4), 0.46) };
                self.shape.fill_with(&veil, |y| seen(fill, y));
                self.shape.outline_with(2.0, &veil, |y| seen(body, y));
            }
        }
        // lime alone is lost on white
        if self.sounding && self.palette.is_light() && self.palette.one_colour() {
            self.shape.outline_with(1.5, &veil, |y| seen(LIME_EDGE, y));
        }
    }
}

/// Everything about the notes that isn't the notes.
pub struct NoteLook<'a> {
    pub palette: Palette,
    pub style: NoteStyle,
    pub shape: NoteShape,
    /// left, right; a muted hand stays as a ghost of itself
    pub hands: (bool, bool),
    pub words: Option<(LabelKind, &'a Fonts)>,
}

impl NoteLook<'_> {
    fn plays(&self, hand: Hand) -> bool {
        match hand {
            Hand::L => self.hands.0,
            Hand::R => self.hands.1,
        }
    }
}

/// Draw every note in the air at song time `t`. They run on above the ceiling
/// and below the keys: what is drawn there afterwards covers them.
pub fn draw_falling(score: &Score, t: f32, field: &FallField, layout: &PianoLayout, look: &NoteLook) {
    let line = layout.top;
    let palette = &look.palette;
    // whites first, so a black key's note is never hidden behind its neighbour
    for blacks in [false, true] {
        for n in score.notes.iter().filter(|n| is_black(n.p) == blacks) {
            let bottom = line - (n.t - t) * field.speed - GAP;
            let height = (n.d * field.speed - GAP * 2.0).max(5.0);
            let top = bottom - height;
            let w = layout.w[n.p as usize];
            if bottom + w < field.ceiling || top - w > line {
                continue;
            }
            let inset = if blacks { 0.0 } else { w * 0.05 };
            let base = palette.hand(n.hand);
            let color = match (blacks, n.hand) {
                (false, _) => base,
                _ if palette.is_light() => rich(base, 0.38, 0.6),
                (true, Hand::L) => rich(base, 0.6, 0.42),
                (true, Hand::R) => rich(base, 0.58, 0.45),
            };
            let plays = look.plays(n.hand);
            let rect = Rect::new(layout.x[n.p as usize] + inset, top, w - inset * 2.0, height);
            let lean = match (look.shape, n.hand) {
                (NoteShape::Straight, _) => 0.0,
                (_, Hand::R) => rect.w * 0.3,
                (_, Hand::L) => -rect.w * 0.3,
            };
            let bar = Bar {
                shape: Shape::new(rect, RADIUS.min(w * 0.24)).leaning(lean),
                color,
                palette,
                hollow: palette.one_colour() && n.hand == Hand::L,
                sounding: plays && t >= n.t && t < n.t + n.d,
                opacity: if plays { 1.0 } else { 0.16 },
                field,
            };
            // two black notes that touch would run into one
            if blacks && palette.one_colour() {
                let r = bar.shape.rect;
                let around = Shape { rect: Rect::new(r.x - 1.5, r.y - 1.5, r.w + 3.0, r.h + 3.0), ..bar.shape };
                around.fill_with(&stops(field), |y| fade(palette.ground, field.seen(y)));
            }
            bar.draw(look.style);

            // the words ride near the end that lands first, where the eye looks
            let Some((kind, fonts)) = look.words.filter(|_| plays) else { continue };
            let Some(text) = label_for(kind, n.p, score.key_sig, n.finger) else { continue };
            let size = (rect.w * 0.62).clamp(9.0, 17.0);
            let size = size * (rect.w * 0.92 / fonts.width(&text, size, Weight::Medium)).min(1.0);
            let foot = bottom.min(line) - size * 0.45;
            if foot - size > top && size >= 7.0 {
                let clear = bar.hollow || (look.style == NoteStyle::Glass && !palette.is_light());
                let ink = if clear && !bar.sounding { palette.line() } else if is_pale(bar.body()) { INK } else { WHITE };
                fonts.centred(&text, rect.x + rect.w / 2.0, foot - size * 0.36, size, Weight::Medium, alpha(ink, 0.95 * field.seen(foot - size)));
            }
        }
    }
}

/// which keys the music is holding down, fading as they are let go; a muted
/// hand doesn't light any
pub fn key_lights(score: &Score, t: f32, hands: (bool, bool)) -> KeyLights {
    const LINGER: f32 = 0.12;
    let mut lights: KeyLights = [None; 128];
    for n in &score.notes {
        let shown = if n.hand == Hand::L { hands.0 } else { hands.1 };
        if !shown || t < n.t || t > n.t + n.d + LINGER {
            continue;
        }
        let on = 1.0 - ((t - n.t - n.d) / LINGER).max(0.0);
        let light = &mut lights[n.p as usize];
        if light.is_none_or(|l| on >= l.on) {
            *light = Some(KeyLight { on, hand: Some(n.hand) });
        }
    }
    lights
}
