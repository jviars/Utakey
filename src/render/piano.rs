//! The 88-key piano along the bottom of the screen.

use macroquad::prelude::*;

use crate::midi::Hand;
use crate::registry::ColorPair;

pub const LOWEST: u8 = 21; // A0
pub const HIGHEST: u8 = 108; // C8

pub fn is_black(p: u8) -> bool {
    matches!(p % 12, 1 | 3 | 6 | 8 | 10)
}

/// Everything about where keys sit, recomputed when the window changes.
pub struct PianoLayout {
    pub white_w: f32,
    pub black_w: f32,
    pub keys_h: f32,
    /// y of the top of the keys — the line notes fall towards
    pub top: f32,
    /// left edge and width per pitch
    pub x: [f32; 128],
    pub w: [f32; 128],
}

impl PianoLayout {
    pub fn new(screen_w: f32, screen_h: f32) -> Self {
        let white_count = (LOWEST..=HIGHEST).filter(|&p| !is_black(p)).count();
        let keys_h = (screen_h * 0.185).clamp(90.0, 240.0);
        let white_w = screen_w / white_count as f32;
        let black_w = white_w * 0.58;
        let top = screen_h - keys_h;

        let mut x = [0f32; 128];
        let mut w = [white_w; 128];

        // whites in order
        let mut i = 0;
        for p in LOWEST..=HIGHEST {
            if !is_black(p) {
                x[p as usize] = i as f32 * white_w;
                i += 1;
            }
        }
        // blacks sit on the boundary after the white key below them
        for p in LOWEST..=HIGHEST {
            if is_black(p) {
                let mut below = p - 1;
                while is_black(below) {
                    below -= 1;
                }
                x[p as usize] = x[below as usize] + white_w - black_w / 2.0;
                w[p as usize] = black_w;
            }
        }

        PianoLayout { white_w, black_w, keys_h, top, x, w }
    }

    /// which key is at a screen position, if any — for clicking the piano
    pub fn key_at(&self, px: f32, py: f32, screen_h: f32) -> Option<u8> {
        if py < self.top || py > screen_h {
            return None;
        }
        // blacks first: they sit on top
        for p in LOWEST..=HIGHEST {
            if is_black(p)
                && px >= self.x[p as usize]
                && px < self.x[p as usize] + self.w[p as usize]
                && py < self.top + self.keys_h * 0.62
            {
                return Some(p);
            }
        }
        for p in LOWEST..=HIGHEST {
            if !is_black(p) && px >= self.x[p as usize] && px < self.x[p as usize] + self.w[p as usize] {
                return Some(p);
            }
        }
        None
    }
}

/// The visible state of one key for a frame.
#[derive(Clone, Copy, Default)]
pub struct KeyLight {
    pub on: f32,
    pub hand: Option<Hand>,
}

#[allow(dead_code)]
fn shade(c: [f32; 3], f: f32) -> Color {
    Color::new((c[0] * f).min(1.0), (c[1] * f).min(1.0), (c[2] * f).min(1.0), 1.0)
}

pub fn hand_color(pair: &ColorPair, hand: Hand) -> [f32; 3] {
    match hand {
        Hand::L => pair.left,
        Hand::R => pair.right,
    }
}

/// Draw the keyboard. `lights` holds per-pitch intensity 0..1 and the hand.
pub fn draw_keyboard(layout: &PianoLayout, lit: &[Option<KeyLight>; 128], pair: &ColorPair, _screen_h: f32) {
    let top = layout.top;
    let kh = layout.keys_h;

    // the bed the keys sit on
    draw_rectangle(0.0, top, layout.white_w * 52.0 + 2.0, kh + 2.0, Color::new(0.03, 0.03, 0.035, 1.0));

    // white keys
    for p in LOWEST..=HIGHEST {
        if is_black(p) {
            continue;
        }
        let x = layout.x[p as usize];
        let w = layout.w[p as usize];
        let light = lit[p as usize].and_then(|l| if l.on > 0.01 { Some(l) } else { None });
        let sink = light.map(|l| l.on * 2.5).unwrap_or(0.0);

        // body: ivory with a soft shadow at the very top
        let steps = 8;
        for s in 0..steps {
            let t0 = s as f32 / steps as f32;
            let y0 = top + (kh - 4.0) * t0;
            let hh = (kh - 4.0) / steps as f32 + 0.5;
            let shade_t = 0.82 + 0.18 * (t0 * 3.0).min(1.0);
            let warm = Color::new(0.96 * shade_t, 0.94 * shade_t, 0.90 * shade_t, 1.0);
            draw_rectangle(x + 0.5, y0 + sink, w - 1.0, hh, warm);
        }

        if let Some(l) = light {
            let rgb = hand_color(pair, l.hand.unwrap_or(Hand::R));
            // the colour wells up from the bottom of the key
            let glow_h = (kh - 4.0) * (0.35 + 0.65 * l.on);
            let gy = top + (kh - 4.0) - glow_h + sink;
            let steps = 6;
            for s in 0..steps {
                let t = s as f32 / steps as f32;
                let alpha = t * l.on * 0.85;
                draw_rectangle(
                    x + 0.5,
                    gy + glow_h * t,
                    w - 1.0,
                    glow_h / steps as f32 + 0.5,
                    Color::new(rgb[0], rgb[1], rgb[2], alpha.min(1.0)),
                );
            }
            // bright lip at the bottom edge
            draw_rectangle(x + 0.5, top + kh - 7.0 + sink, w - 1.0, 3.0, Color::new(rgb[0], rgb[1], rgb[2], l.on));
        }

        // the gap between keys
        draw_rectangle(x + w - 1.0, top, 1.0, kh - 4.0, Color::new(0.10, 0.10, 0.11, 1.0));
    }

    // black keys
    for p in LOWEST..=HIGHEST {
        if !is_black(p) {
            continue;
        }
        let x = layout.x[p as usize];
        let w = layout.w[p as usize];
        let bh = kh * 0.62;
        let light = lit[p as usize].and_then(|l| if l.on > 0.01 { Some(l) } else { None });
        let sink = light.map(|l| l.on * 2.0).unwrap_or(0.0);

        // body: near-black with a lighter face towards the bottom edge
        let steps = 6;
        for s in 0..steps {
            let t0 = s as f32 / steps as f32;
            let y0 = top + (bh - 4.0) * t0;
            let hh = (bh - 4.0) / steps as f32 + 0.5;
            let base = 0.06 + 0.10 * t0;
            draw_rectangle(x, y0 + sink, w, hh, Color::new(base, base, base * 1.15, 1.0));
        }
        // front face highlight strip
        draw_rectangle(x, top + bh - 5.0 + sink, w, 2.0, Color::new(0.28, 0.28, 0.3, 1.0));

        if let Some(l) = light {
            let rgb = hand_color(pair, l.hand.unwrap_or(Hand::R));
            let alpha = (l.on * 0.9).min(1.0);
            draw_rectangle(x, top + sink, w, bh - 4.0, Color::new(rgb[0] * 0.55, rgb[1] * 0.55, rgb[2] * 0.55, alpha * 0.8));
            draw_rectangle(x, top + bh - 6.0 + sink, w, 3.0, Color::new(rgb[0], rgb[1], rgb[2], alpha));
        }
    }
}

/// written on the keys themselves — note names at the bottom of the whites,
/// octave numbers on the C's, whatever the label kind asks for
pub fn draw_key_labels(layout: &PianoLayout, kind: crate::labels::LabelKind, key_sig: i8, font: &Font) {
    if kind == crate::labels::LabelKind::None {
        return;
    }
    let kh = layout.keys_h;
    for p in LOWEST..=HIGHEST {
        let Some(text) = crate::labels::label_for(kind, p, key_sig, None) else { continue };
        let black = is_black(p);
        let size = if black { 8u16 } else { 10u16 };
        let dims = measure_text(&text, Some(font), size, 1.0);
        let w = layout.w[p as usize];
        if dims.width > w + 4.0 {
            continue;
        }
        let x = layout.x[p as usize] + (w - dims.width) / 2.0;
        // whites carry their words near the bottom; blacks, on the front face
        let y = if black {
            layout.top + kh * 0.62 - 6.0
        } else {
            layout.top + kh - 8.0
        };
        let color = if black {
            Color::new(0.75, 0.72, 0.66, 0.55)
        } else {
            Color::new(0.20, 0.19, 0.17, 0.5)
        };
        draw_text_ex(
            &text,
            x,
            y,
            TextParams { font: Some(font), font_size: size, color, ..Default::default() },
        );
    }
}
