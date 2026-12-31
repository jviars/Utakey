//! The falling notes.

use macroquad::prelude::*;

use crate::labels::{label_for, LabelKind};
use crate::midi::{Hand, Score};
use crate::render::gfx::{alpha, fade, mix, rgb, shadow, smooth, Shape};
use crate::render::palette::{is_pale, rich, Palette, JET};
use crate::render::piano::{is_black, KeyLight, KeyLights, PianoLayout};
use crate::render::words::{letters_last, Fonts, Weight};
use crate::render::theme::theme;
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
    pub fn seen(&self, y: f32) -> f32 {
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

/// a faint line across where each bar begins, coming down with the notes
pub fn draw_bar_lines(bars: &[f32], t: f32, layout: &PianoLayout, field: &FallField, palette: &Palette) {
    let line = alpha(palette.line(), if palette.is_light() { 0.10 } else { 0.13 });
    let first = bars.partition_point(|bar| *bar < t);
    for bar in &bars[first..] {
        let y = (layout.top - (bar - t) * field.speed - GAP / 2.0).round();
        if y < field.ceiling {
            break;
        }
        draw_rectangle(layout.rect.x, y, layout.rect.w, 1.0, fade(line, field.seen(y)));
    }
}

/// How quiet each strength is for this piece, 0 for its loud notes to 1 for
/// its softest. Pieces differ in how hard they are struck altogether, and in
/// some every note is the same.
fn quietness(score: &Score) -> [f32; 128] {
    let mut counts = [0usize; 128];
    let of = |v: f32| (v * 127.0).round().clamp(0.0, 127.0) as usize;
    score.notes.iter().for_each(|n| counts[of(n.v)] += 1);
    // a few very soft or loud ones don't count
    let few = score.notes.len() / 12;
    let end = |along: Vec<usize>| {
        let mut passed = 0;
        along.into_iter().find(|v| {
            passed += counts[*v];
            passed > few
        })
    };
    let (low, high) = (end((0..128).collect()).unwrap_or(0) as f32, end((0..128).rev().collect()).unwrap_or(127) as f32);
    let apart = high - low;
    // where they hardly differ, neither does the look
    let much = smooth(6.0, 30.0, apart);
    std::array::from_fn(|v| much * ((high - v as f32) / apart.max(1.0)).clamp(0.0, 1.0))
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
            (true, true) => theme().accent,
            (true, false) if self.palette.is_light() => mix(self.color, JET, 0.25),
            (true, false) => mix(self.color, WHITE, 0.42),
        }
    }

    fn draw(&self, style: NoteStyle, shadows: bool) {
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
                if shadows && r.y > self.field.ceiling {
                    shadow(Rect::new(r.x, r.y + 5.0, r.w, r.h), RADIUS, 14.0, seen(Color::new(0.0, 0.0, 0.0, if self.palette.is_light() { 0.16 } else { 0.28 }), middle));
                }
                let (light, dark) = (mix(body, WHITE, 0.3), mix(body, JET, 0.18));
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
            self.shape.outline_with(1.5, &veil, |y| seen(theme().accent_edge, y));
        }
    }
}

/// Everything about the notes that isn't the notes.
#[derive(Clone, Copy)]
pub struct NoteLook<'a> {
    pub palette: Palette,
    pub style: NoteStyle,
    pub shape: NoteShape,
    /// left, right; a muted hand stays as a ghost of itself
    pub hands: (bool, bool),
    pub words: Option<(LabelKind, &'a Fonts)>,
    /// soft notes are paler than loud ones
    pub loudness: bool,
    /// under the shaded ones
    pub shadows: bool,
    /// only there to compare others with
    pub faint: bool,
    /// which of the notes are none of the piece's, if they are your own
    pub wrong: &'a [bool],
    /// a finger for each of them, for where the file has none; see `fingering.rs`
    pub fingers: &'a [u8],
}

/// a note you played that isn't written
const WRONG: Color = rgb(0xE5674B);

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
    let quiet = if look.loudness { quietness(score) } else { [0.0; 128] };
    // whites first, so a black key's note is never hidden behind its neighbour
    for blacks in [false, true] {
        letters_last(|| draw_kind(blacks, score, t, field, layout, look, &quiet));
    }
}

/// the notes of all the white keys, or of the black ones
fn draw_kind(blacks: bool, score: &Score, t: f32, field: &FallField, layout: &PianoLayout, look: &NoteLook, quiet: &[f32; 128]) {
    let line = layout.top;
    let palette = &look.palette;
    for (i, n) in score.notes.iter().enumerate().filter(|(_, n)| is_black(n.p) == blacks) {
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
            // black and white has no colour to make stronger
            _ if palette.one_colour() => mix(base, JET, 0.2),
            (true, Hand::L) => rich(base, 0.6, 0.42),
            (true, Hand::R) => rich(base, 0.58, 0.45),
        };
        // towards the ground, but never so far that it is lost on it
        let color = mix(color, palette.ground, 0.4 * quiet[(n.v * 127.0).round().clamp(0.0, 127.0) as usize]);
        let wrong = look.wrong.get(i).is_some_and(|wrong| *wrong);
        let color = if wrong { WRONG } else { color };
        let plays = look.plays(n.hand) && !look.faint;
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
            hollow: palette.one_colour() && n.hand == Hand::L && !wrong,
            sounding: plays && !wrong && t >= n.t && t < n.t + n.d,
            opacity: if plays { 1.0 } else if look.faint { 0.26 } else { 0.16 },
            field,
        };
        // two black notes that touch would run into one
        if blacks && palette.one_colour() {
            let r = bar.shape.rect;
            let around = Shape { rect: Rect::new(r.x - 1.5, r.y - 1.5, r.w + 3.0, r.h + 3.0), ..bar.shape };
            around.fill_with(&stops(field), |y| fade(palette.ground, field.seen(y)));
        }
        bar.draw(look.style, look.shadows);

        // the words ride near the end that lands first, where the eye looks
        let Some((kind, fonts)) = look.words.filter(|_| plays) else { continue };
        let Some(text) = label_for(kind, n.p, score.key_sig, n.finger.or(look.fingers.get(i).copied().filter(|f| *f > 0))) else { continue };
        let size = (rect.w * 0.62).clamp(9.0, 17.0);
        let size = size * (rect.w * 0.92 / fonts.width(&text, size, Weight::Medium)).min(1.0);
        let foot = bottom.min(line) - size * 0.45;
        if foot - size > top && size >= 7.0 {
            let clear = bar.hollow || (look.style == NoteStyle::Glass && !palette.is_light());
            let ink = if clear && !bar.sounding { palette.line() } else if is_pale(bar.body()) { JET } else { WHITE };
            fonts.centred(&text, rect.x + rect.w / 2.0, foot - size * 0.36, size, Weight::Medium, alpha(ink, 0.95 * field.seen(foot - size)));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::Note;

    fn played(loud: &[f32]) -> Score {
        let note = |v: &f32| Note { t: 0.0, d: 1.0, s: 1.0, p: 60, v: *v, hand: Hand::R, track: 0, tick_on: 0, tick_off: 1, finger: None, alter: None, soft: false, half: None };
        Score { notes: loud.iter().map(note).collect(), division: 480, tempo_map: vec![(0, 500_000)], key_sig: 0, time_sig: (4, 2), bars: vec![], bass: vec![], track_names: vec![], duration: 1.0, asks: Default::default(), pedal: Vec::new() }
    }

    #[test]
    fn soft_notes_are_paler_only_where_loudness_varies() {
        assert!(quietness(&played(&[0.6; 40])).iter().all(|q| *q == 0.0));
        let mixed: Vec<f32> = (0..40).map(|i| 0.2 + 0.02 * i as f32).collect();
        let quiet = quietness(&played(&mixed));
        assert!(quiet[25] > 0.95 && quiet[126] == 0.0 && (0.2..0.8).contains(&quiet[76]), "{quiet:?}");
        assert!(quietness(&played(&[])).iter().all(|q| q.is_finite()));
    }
}
