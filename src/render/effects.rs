//! Note effects and air effects.
//!
//! Note effects are little bursts of state: something happens where a key is
//! struck — rings spread, petals lift, dust rises. Air effects are weather:
//! mist, rain and snow drifting through the scene whether or not the music
//! plays. Weather is a pure function of time, so scrubbing never disturbs it.

use macroquad::prelude::*;

use crate::midi::{Hand, Score};
use crate::registry::ColorPair;
use crate::render::piano::{hand_color, PianoLayout};
use crate::settings::{AirEffect, NoteEffect};

/// a tiny deterministic hash noise — particles must not flicker frame to frame
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x
}

fn hashf(i: u32) -> f32 {
    hash(i) as f32 / u32::MAX as f32
}

struct Burst {
    t: f32,
    x: f32,
    pitch: u8,
    hand: Hand,
    vel: f32,
}

/// state for note effects: remembers what has already burst
pub struct NoteEffects {
    bursts: Vec<Burst>,
    seen_until: f32,
    /// soft round particle texture, made once
    puff: Option<Texture2D>,
}

impl NoteEffects {
    pub fn new() -> Self {
        NoteEffects { bursts: Vec::new(), seen_until: 0.0, puff: None }
    }

    fn puff_tex(&mut self) -> Texture2D {
        if self.puff.is_none() {
            let s = 64u16;
            let mut img = Image::gen_image_color(s, s, Color::new(1.0, 1.0, 1.0, 0.0));
            for y in 0..s as u32 {
                for x in 0..s as u32 {
                    let dx = x as f32 / s as f32 - 0.5;
                    let dy = y as f32 / s as f32 - 0.5;
                    let d = (dx * dx + dy * dy).sqrt() * 2.0;
                    let a = (1.0 - d).max(0.0).powi(2);
                    img.set_pixel(x, y, Color::new(1.0, 1.0, 1.0, a));
                }
            }
            let tex = Texture2D::from_image(&img);
            tex.set_filter(FilterMode::Linear);
            self.puff = Some(tex);
        }
        self.puff.clone().unwrap()
    }

    /// collect note-ons since the last frame, then draw whatever is alive.
    /// a jump in time (scrubbing) resyncs quietly instead of bursting
    pub fn draw(
        &mut self,
        score: &Score,
        t: f32,
        layout: &PianoLayout,
        pair: &ColorPair,
        effect: NoteEffect,
        hands: (bool, bool),
        dt: f32,
    ) {
        if effect == NoteEffect::None {
            self.seen_until = t;
            return;
        }
        let jumped = (t - self.seen_until).abs() > 0.75;
        if !jumped {
            let from = self.seen_until;
            for n in &score.notes {
                if n.t > from && n.t <= t + 0.0001 && n.t < t + 0.25 {
                    let on = match n.hand {
                        Hand::L => hands.0,
                        Hand::R => hands.1,
                    };
                    if on {
                        self.bursts.push(Burst {
                            t: n.t,
                            x: layout.x[n.p as usize] + layout.w[n.p as usize] / 2.0,
                            pitch: n.p,
                            hand: n.hand,
                            vel: n.v,
                        });
                    }
                }
            }
        }
        self.seen_until = t;

        // prune the dead — a small vec, cheap enough each frame
        self.bursts.retain(|b| t - b.t < 3.2);
        if self.bursts.is_empty() {
            return;
        }
        let puff = self.puff_tex();
        let top = layout.top;

        for b in &self.bursts {
            let age = t - b.t;
            if age < 0.0 {
                continue;
            }
            let rgb = hand_color(pair, b.hand);
            match effect {
                NoteEffect::Ripples => draw_ripple(b, age, top, rgb),
                NoteEffect::Petals => draw_petals(&puff, b, age, top, rgb),
                NoteEffect::Dust => draw_dust(&puff, b, age, top, rgb),
                NoteEffect::None => {}
            }
        }
        let _ = dt;
    }
}

/// ripples: flat rings spreading over the keys, elliptical like water seen
/// from a low window
fn draw_ripple(b: &Burst, age: f32, top: f32, rgb: [f32; 3]) {
    let count = 2;
    for k in 0..count {
        let a0 = age - k as f32 * 0.22;
        if a0 < 0.0 {
            continue;
        }
        let life = 1.1;
        if a0 > life {
            continue;
        }
        let u = a0 / life;
        let ease = 1.0 - (1.0 - u).powi(2);
        let rx = 6.0 + ease * 54.0 * (0.7 + b.vel * 0.6);
        let ry = rx * 0.26;
        let alpha = (1.0 - u) * 0.5 * (0.5 + b.vel * 0.5);
        let color = Color::new(rgb[0], rgb[1], rgb[2], alpha);
        draw_ellipse_lines(b.x, top + 4.0, rx, ry, 0.0, 1.5, color);
    }
}

/// petals: small curved shapes lifting off the key, swaying as they rise
fn draw_petals(_puff: &Texture2D, b: &Burst, age: f32, top: f32, rgb: [f32; 3]) {
    let life = 2.6;
    if age > life {
        return;
    }
    let n = 5;
    for i in 0..n {
        let h1 = hashf((b.pitch as u32) * 131 + i * 17 + 5);
        let h2 = hashf((b.pitch as u32) * 131 + i * 17 + 9);
        let h3 = hashf((b.pitch as u32) * 131 + i * 17 + 13);
        let delay = h1 * 0.35;
        let a = age - delay;
        if a < 0.0 {
            continue;
        }
        let u = (a / life).min(1.0);
        let rise = 30.0 + 66.0 * h2;
        let y = top - u * u * rise * 2.0;
        let sway = (u * 5.2 + h3 * 6.28).sin() * (6.0 + 12.0 * h1);
        let drift = (h2 - 0.5) * 44.0 * u;
        let x = b.x + sway + drift;
        let size = 4.5 + h3 * 5.0;
        let alpha = if u < 0.12 { u / 0.12 } else { 1.0 - (u - 0.12) / 0.88 };
        let rot = h1 * 360.0 + u * (140.0 + h2 * 160.0) * if h3 > 0.5 { 1.0 } else { -1.0 };
        let color = Color::new(rgb[0], rgb[1], rgb[2], alpha * 0.85);
        let pale = Color::new((rgb[0] + 0.6) / 1.6, (rgb[1] + 0.6) / 1.6, (rgb[2] + 0.6) / 1.6, alpha * 0.7);
        // a petal: two slim ellipses turned a little apart, like a leaf folding
        let rad = rot.to_radians();
        let c = rad.cos();
        let s = rad.sin();
        let pw = size * 0.55;
        let ph = size * 1.15;
        draw_petal(x, y, pw, ph, c, s, color);
        draw_petal(x, y - ph * 0.16, pw * 0.55, ph * 0.7, c, s, pale);
    }
}

/// dust: bright motes rising fast, twinkling out
fn draw_dust(puff: &Texture2D, b: &Burst, age: f32, top: f32, rgb: [f32; 3]) {
    let life = 1.9;
    if age > life {
        return;
    }
    let n = 8;
    for i in 0..n {
        let h1 = hashf((b.pitch as u32) * 389 + i * 31 + 3);
        let h2 = hashf((b.pitch as u32) * 389 + i * 31 + 7);
        let h3 = hashf((b.pitch as u32) * 389 + i * 31 + 11);
        let delay = h1 * 0.2;
        let a = age - delay;
        if a < 0.0 {
            continue;
        }
        let u = (a / life).min(1.0);
        let ease = 1.0 - (1.0 - u).powi(3);
        let y = top - 6.0 - ease * (46.0 + 60.0 * h2);
        let x = b.x + (h1 - 0.5) * 30.0 + (u * 4.0 + h3 * 6.28).sin() * 5.0;
        let twinkle = 0.55 + 0.45 * (u * 14.0 + h2 * 6.28).sin();
        let alpha = (1.0 - u) * twinkle * 0.65;
        let size = 1.6 + h3 * 2.6;
        let warm = 0.35;
        let color = Color::new(
            rgb[0] * (1.0 - warm) + 1.0 * warm,
            rgb[1] * (1.0 - warm) + 0.95 * warm,
            rgb[2] * (1.0 - warm) + 0.8 * warm,
            alpha,
        );
        draw_texture_ex(
            puff,
            x - size,
            y - size,
            color,
            DrawTextureParams { dest_size: Some(vec2(size * 2.0, size * 2.0)), ..Default::default() },
        );
    }
}

/// weather: a pure function of the time, no memory at all
pub fn draw_air(effect: AirEffect, t: f32, sw: f32, sh: f32, puff: &Texture2D) {
    match effect {
        AirEffect::None => {}
        AirEffect::Mist => draw_mist(t, sw, sh, puff),
        AirEffect::Rain => draw_rain(t, sw, sh),
        AirEffect::Snow => draw_snow(t, sw, sh, puff),
    }
}

fn draw_mist(t: f32, sw: f32, sh: f32, puff: &Texture2D) {
    // broad soft banks sliding slowly at different depths
    for i in 0..5u32 {
        let h1 = hashf(i * 71 + 1);
        let h2 = hashf(i * 71 + 2);
        let h3 = hashf(i * 71 + 3);
        let depth = 0.4 + 0.6 * h2; // far banks move less
        let speed = 14.0 + 26.0 * h1;
        let w = sw * (0.5 + h3 * 0.7);
        let h = sh * (0.16 + h2 * 0.16);
        let period = sw + w * 2.0;
        let x = ((h1 * period + t * speed * depth) % period) - w;
        let y = sh * (0.25 + 0.62 * h2);
        let breathe = 0.75 + 0.25 * (t * 0.11 + h3 * 6.28).sin();
        let alpha = 0.085 * breathe * depth;
        draw_texture_ex(
            puff,
            x,
            y - h / 2.0,
            Color::new(0.82, 0.88, 0.85, alpha),
            DrawTextureParams { dest_size: Some(vec2(w * 2.0, h)), ..Default::default() },
        );
    }
}

fn draw_rain(t: f32, sw: f32, sh: f32) {
    // fine streaks slanting down; three depths of speed and brightness
    let count = 110u32;
    let slant = 0.22;
    for i in 0..count {
        let h1 = hashf(i * 913 + 1);
        let h2 = hashf(i * 913 + 2);
        let h3 = hashf(i * 913 + 3);
        let depth = 0.5 + 0.5 * h3;
        let speed = (540.0 + 300.0 * h2) * depth;
        let span = sh + 80.0;
        let y = ((h1 * span + t * speed) % span) - 40.0;
        let x = (h2 * (sw + span * slant) - y * slant) % (sw + 40.0) - 20.0;
        let len = 13.0 + 14.0 * depth;
        let alpha = 0.05 + 0.11 * depth;
        draw_line(
            x,
            y,
            x - len * slant,
            y + len,
            1.0,
            Color::new(0.75, 0.82, 0.85, alpha),
        );
    }
}

fn draw_snow(t: f32, sw: f32, sh: f32, puff: &Texture2D) {
    let count = 70u32;
    for i in 0..count {
        let h1 = hashf(i * 331 + 1);
        let h2 = hashf(i * 331 + 2);
        let h3 = hashf(i * 331 + 3);
        let depth = 0.4 + 0.6 * h3;
        let speed = (26.0 + 42.0 * h2) * depth;
        let span = sh + 60.0;
        let y = ((h1 * span + t * speed) % span) - 30.0;
        let sway = (t * (0.5 + h2 * 0.7) + h1 * 6.28).sin() * (14.0 + 26.0 * h2);
        let x = (h2 * sw + sway).rem_euclid(sw);
        let size = (1.5 + h3 * 3.4) * depth;
        let alpha = (0.25 + 0.45 * depth) * (0.7 + 0.3 * (t * 0.8 + h1 * 6.28).sin());
        draw_texture_ex(
            puff,
            x - size,
            y - size,
            Color::new(0.93, 0.95, 0.97, alpha),
            DrawTextureParams { dest_size: Some(vec2(size * 2.0, size * 2.0)), ..Default::default() },
        );
    }
}

/// the shared soft-particle texture for weather — weather has no state,
/// so this texture is built once here and handed around
pub fn make_puff() -> Texture2D {
    let s = 64u16;
    let mut img = Image::gen_image_color(s, s, Color::new(1.0, 1.0, 1.0, 0.0));
    for y in 0..s as u32 {
        for x in 0..s as u32 {
            let dx = x as f32 / s as f32 - 0.5;
            let dy = y as f32 / s as f32 - 0.5;
            let d = (dx * dx + dy * dy).sqrt() * 2.0;
            let a = (1.0 - d).max(0.0).powi(2);
            img.set_pixel(x, y, Color::new(1.0, 1.0, 1.0, a));
        }
    }
    let tex = Texture2D::from_image(&img);
    tex.set_filter(FilterMode::Linear);
    tex
}

/// a petal shape: a lens built from two arcs, drawn as a triangle fan in
/// the frame rotated by (cos, sin)
fn draw_petal(cx: f32, cy: f32, w: f32, h: f32, c: f32, s: f32, color: Color) {
    let seg = 12;
    let mut pts = Vec::with_capacity(seg * 2 + 2);
    // upper arc: from tip to tip bulging right, lower arc bulging left
    for i in 0..=seg {
        let u = i as f32 / seg as f32;
        let yy = -h / 2.0 + u * h;
        let xx = (u * std::f32::consts::PI).sin() * w;
        pts.push((xx, yy));
    }
    for i in (0..=seg).rev() {
        let u = i as f32 / seg as f32;
        let yy = -h / 2.0 + u * h;
        let xx = -(u * std::f32::consts::PI).sin() * w;
        pts.push((xx, yy));
    }
    let mut vertices = Vec::with_capacity(pts.len() + 1);
    vertices.push(Vertex::new(cx, cy, 0.0, 0.0, 0.0, color));
    for &(px, py) in &pts {
        let rx = px * c - py * s;
        let ry = px * s + py * c;
        vertices.push(Vertex::new(cx + rx, cy + ry, 0.0, 0.0, 0.0, color));
    }
    let mut indices = Vec::new();
    for i in 1..vertices.len() {
        indices.push(0u16);
        indices.push(i as u16);
        indices.push((i % (vertices.len() - 1)) as u16 + 1);
    }
    draw_mesh(&Mesh { vertices, indices, texture: None });
}
