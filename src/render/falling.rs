//! The falling note bars.

use macroquad::prelude::*;

use crate::labels::{label_for, LabelKind};
use crate::midi::{Hand, Score};
use crate::registry::ColorPair;
use crate::render::piano::{hand_color, is_black, PianoLayout};
use crate::render::shapes::{draw, rounded_rect, rounded_rect_gradient, rounded_rect_ring};
use crate::settings::NoteStyle;

/// How the field of falling notes maps time to pixels.
pub struct FallField {
    pub bottom: f32,  // y where notes land (top of the keys)
    pub speed: f32,   // pixels per second
}

impl FallField {
    /// speed set so a note takes `fall_seconds` to cross the visible air —
    /// from beneath the sheet music down to the keys
    pub fn new(layout: &PianoLayout, fall_seconds: f32, ceiling: f32) -> Self {
        let visible = (layout.top - ceiling).max(100.0);
        FallField { bottom: layout.top, speed: visible / fall_seconds }
    }
}

fn dim(c: [f32; 3], f: f32) -> Color {
    Color::new(c[0] * f, c[1] * f, c[2] * f, 1.0)
}

fn lit(c: [f32; 3], f: f32) -> Color {
    Color::new((c[0] * f).min(1.0), (c[1] * f).min(1.0), (c[2] * f).min(1.0), 1.0)
}

#[allow(dead_code)]
fn with_alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

/// Draw one note bar in the given style.
#[allow(clippy::too_many_arguments)]
fn bar(
    x: f32,
    top: f32,
    w: f32,
    h: f32,
    base: [f32; 3],
    black: bool,
    style: NoteStyle,
    ringing: bool,
    clip_bottom: f32,
) {
    let depth = if black { 0.82 } else { 1.0 };
    let main_rgb = [base[0] * depth, base[1] * depth, base[2] * depth];
    let main = Color::new(main_rgb[0], main_rgb[1], main_rgb[2], 1.0);
    let radius = (w / 3.2).min(9.0).min(h / 2.0);

    match style {
        NoteStyle::Solid => {
            let c = if ringing { lit(base, 1.06) } else { main };
            draw(&rounded_rect(x, top, w, h, radius, c));
        }
        NoteStyle::Shaded => {
            let top_c = lit(main_rgb, if ringing { 1.28 } else { 1.14 });
            let bot_c = dim(main_rgb, 0.72);
            draw(&rounded_rect_gradient(x, top, w, h, radius, top_c, bot_c));
            // a hairline of light along the top edge
            if h > 6.0 {
                let edge = Color::new(1.0, 1.0, 1.0, if ringing { 0.30 } else { 0.16 });
                draw_rectangle(x + radius * 0.6, top + 1.0, w - radius * 1.2, 1.5, edge);
            }
        }
        NoteStyle::Glass => {
            // translucent body, bright rim, one specular streak
            let body = Color::new(main.r, main.g, main.b, if ringing { 0.62 } else { 0.45 });
            draw(&rounded_rect(x, top, w, h, radius, body));
            let rim = Color::new(
                (main.r * 1.5).min(1.0),
                (main.g * 1.5).min(1.0),
                (main.b * 1.5).min(1.0),
                if ringing { 0.95 } else { 0.6 },
            );
            draw(&rounded_rect_ring(x, top, w, h, radius, 1.6, rim));
            // the streak: a pale diagonal sliver near the top of the bar
            if h > 14.0 {
                let sw = w * 0.32;
                let sx = x + w * 0.16;
                let spec = Color::new(1.0, 1.0, 1.0, if ringing { 0.30 } else { 0.16 });
                let mesh = rounded_rect(sx, top + 3.0, sw, (h - 6.0) * 0.55, sw / 2.0, spec);
                draw(&mesh);
            }
            let _ = clip_bottom;
        }
    }
}

/// Draw every visible bar for this frame. Returns nothing; pure painting.
/// `ceiling` is the bottom edge of the sheet music strip — bars slide in
/// beneath it rather than crossing the notation.
#[allow(clippy::too_many_arguments)]
pub fn draw_falling(
    score: &Score,
    t: f32,
    field: &FallField,
    layout: &PianoLayout,
    pair: &ColorPair,
    style: NoteStyle,
    hands: (bool, bool),
    ceiling: f32,
    labels: (LabelKind, &Font),
) {
    let line = field.bottom;
    let speed = field.speed;
    let (label_kind, font) = labels;

    for n in &score.notes {
        let show = match n.hand {
            Hand::L => hands.0,
            Hand::R => hands.1,
        };
        if !show {
            continue;
        }
        let bottom = line - (n.t - t) * speed;
        let height = (n.d * speed - 2.0).max(6.0);
        let top = bottom - height;
        if bottom < ceiling - 20.0 || top > line {
            continue;
        }

        let black = is_black(n.p);
        let inset = if black { 0.5 } else { 2.5 };
        let x = layout.x[n.p as usize] + inset;
        let w = layout.w[n.p as usize] - inset * 2.0;
        let rgb = hand_color(pair, n.hand);
        let ringing = t >= n.t && t < n.t + n.d;

        // clip: bars never paint over the keys nor into the sheet music
        let visible_bottom = bottom.min(line);
        let visible_top = top.max(ceiling);
        let h = visible_bottom - visible_top;
        if h <= 0.0 {
            continue;
        }
        bar(x, visible_top, w, h, rgb, black, style, ringing, line);

        // the label rides near the bar's leading end, where the eye looks
        if label_kind != LabelKind::None && h >= 15.0 && w >= 11.0 {
            if let Some(text) = label_for(label_kind, n.p, score.key_sig, n.finger) {
                let size = 11u16;
                let dims = measure_text(&text, Some(font), size, 1.0);
                if dims.width < w - 2.0 {
                    let lx = x + (w - dims.width) / 2.0;
                    let ly = visible_bottom - 5.0;
                    draw_text_ex(
                        &text,
                        lx,
                        ly,
                        TextParams {
                            font: Some(font),
                            font_size: size,
                            color: Color::new(0.05, 0.05, 0.06, 0.72),
                            ..Default::default()
                        },
                    );
                }
            }
        }
    }
}

/// per-key light state for one frame
pub type KeyStates = [Option<crate::render::piano::KeyLight>; 128];

/// collect per-key light intensities for this frame; a muted hand neither
/// falls nor lights
pub fn key_lights(score: &Score, t: f32, hands: (bool, bool)) -> KeyStates {
    let mut lights: KeyStates = [None; 128];
    for n in &score.notes {
        let show = match n.hand {
            Hand::L => hands.0,
            Hand::R => hands.1,
        };
        if !show {
            continue;
        }
        if t < n.t || t > n.t + n.d + 0.18 {
            continue;
        }
        let on = if t < n.t + n.d { 1.0 } else { 1.0 - (t - n.t - n.d) / 0.18 };
        let cur = &mut lights[n.p as usize];
        if cur.map(|c| on >= c.on).unwrap_or(true) {
            *cur = Some(crate::render::piano::KeyLight { on, hand: Some(n.hand) });
        }
    }
    lights
}
