//! Small events where a key is struck — rings, petals, dust — and weather in
//! the air. Both keep ordinary time, not the music's: petals finish falling
//! when you pause, and snow doesn't jump when you skip ahead.

use std::f32::consts::{PI, TAU};

use macroquad::prelude::*;

use crate::midi::{Hand, Score};
use crate::render::gfx::{alpha, mix, rgb, smooth, wash};
use crate::render::palette::Palette;
use crate::render::piano::PianoLayout;
use crate::render::theme::theme;
use crate::settings::{AirEffect, NoteEffect};

/// a tiny repeatable noise — particles must not flicker frame to frame
fn hash(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x as f32 / u32::MAX as f32
}

struct Burst {
    age: f32,
    seed: u32,
    x: f32,
    /// a long note makes more of an entrance than a passing one
    size: f32,
    color: Color,
}

/// more than this at once is fog, not decoration
const MOST_BURSTS: usize = 48;

pub struct NoteEffects {
    bursts: Vec<Burst>,
    seen_until: f32,
    count: u32,
}

impl Default for NoteEffects {
    fn default() -> Self {
        NoteEffects { bursts: Vec::new(), seen_until: f32::MAX, count: 0 }
    }
}

impl NoteEffects {
    /// the notes that began since the last frame. A jump, forwards or back,
    /// carries on quietly from where it lands
    fn begun<'a>(&mut self, score: &'a Score, t: f32) -> impl Iterator<Item = &'a crate::midi::Note> {
        let from = std::mem::replace(&mut self.seen_until, t);
        let flowed = t > from && t - from < 0.5;
        score.notes.iter().filter(move |n| flowed && n.t > from && n.t <= t)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, score: &Score, t: f32, layout: &PianoLayout, palette: &Palette, effect: NoteEffect, hands: (bool, bool), dt: f32, puff: &Texture2D) {
        for n in self.begun(score, t) {
            let plays = if n.hand == Hand::L { hands.0 } else { hands.1 };
            if effect == NoteEffect::None || !plays {
                continue;
            }
            self.count = self.count.wrapping_add(1);
            self.bursts.push(Burst {
                age: 0.0,
                seed: self.count.wrapping_mul(977),
                x: layout.centre(n.p),
                size: (0.55 + n.d * 0.5).min(1.0) * (0.75 + n.v * 0.25),
                color: if palette.is_light() && palette.one_colour() { theme().accent_edge } else { palette.sounding(n.hand) },
            });
        }
        self.bursts.iter_mut().for_each(|b| b.age += dt);
        self.bursts.retain(|b| b.age < 2.9);
        let extra = self.bursts.len().saturating_sub(MOST_BURSTS);
        self.bursts.drain(..extra);

        for b in &self.bursts {
            match effect {
                NoteEffect::Ripples => ripples(b, layout.top),
                NoteEffect::Petals => petals(b, layout.top),
                NoteEffect::Dust => dust(b, layout.top, puff),
                NoteEffect::None => {}
            }
        }
    }
}

/// quick at first, then settling
fn settle(u: f32) -> f32 {
    1.0 - (1.0 - u.clamp(0.0, 1.0)).powi(3)
}

/// two rings spreading over the line, as on water; only the half above shows
fn ripples(b: &Burst, line: f32) {
    for i in 0..2 {
        let i = i as f32;
        let u = b.age / (1.1 + i * 0.4);
        if u >= 1.0 {
            continue;
        }
        let grown = 0.16 + (0.89 + i * 0.5) * settle(u);
        let (rx, ry) = (105.0 * grown * b.size, 52.0 * grown * b.size);
        let color = alpha(b.color, (0.95 - i * 0.3) * (1.0 - settle(u)));
        let width = (3.5 - i) * grown.min(1.0);
        let mut last = vec2(b.x - rx, line);
        for step in 1..=28 {
            let angle = PI + PI * step as f32 / 28.0;
            let next = vec2(b.x + rx * angle.cos(), line + ry * angle.sin());
            draw_line(last.x, last.y, next.x, next.y, width, color);
            last = next;
        }
    }
}

fn petals(b: &Burst, line: f32) {
    for i in 0..4 {
        let r = |k: u32| hash(b.seed + i * 31 + k);
        let u = b.age / (1.9 + r(1) * 0.9);
        if u >= 1.0 {
            continue;
        }
        // up and out, then drifting sideways as it lets go
        let (across, up, turn) = ((r(2) - 0.5) * 170.0, 110.0 + r(3) * 190.0, (r(4) - 0.5) * 9.0);
        let (x, y, seen) = if u < 0.35 {
            let v = settle(u / 0.35);
            (across * 0.5 * v, up * 0.7 * v, 0.95 * (u / 0.12).min(1.0))
        } else {
            let v = (u - 0.35) / 0.65;
            (across * (0.5 + 0.8 * v), up * (0.7 + 0.02 * v), 0.95 * (1.0 - v))
        };
        let size = 9.0 + r(5) * 8.0;
        petal(vec2(b.x + x * b.size, line - y * b.size), size, turn * u + r(6) * TAU, alpha(mix(b.color, WHITE, r(7) * 0.45), seen));
    }
}

/// a leaf shape: pointed at one end, round at the other
fn petal(at: Vec2, size: f32, angle: f32, color: Color) {
    const STEPS: usize = 14;
    let turn = Vec2::from_angle(angle);
    let mut vertices = vec![Vertex::new(at.x, at.y, 0.0, 0.0, 0.0, color)];
    for i in 0..STEPS {
        let a = i as f32 / STEPS as f32 * TAU;
        let half = (a / 2.0).sin();
        let p = turn.rotate(vec2(a.cos() * size * 0.5, a.sin() * half * size * 0.42));
        vertices.push(Vertex::new(at.x + p.x, at.y + p.y, 0.0, 0.0, 0.0, color));
    }
    let indices = (0..STEPS as u16).flat_map(|i| [0, i + 1, (i + 1) % STEPS as u16 + 1]).collect();
    draw_mesh(&Mesh { vertices, indices, texture: None });
}

fn dust(b: &Burst, line: f32, puff: &Texture2D) {
    for i in 0..12 {
        let r = |k: u32| hash(b.seed + i * 37 + k);
        let u = b.age / (1.0 + r(1) * 0.9);
        if u >= 1.0 {
            continue;
        }
        let v = settle(u);
        let size = (3.0 + r(4) * 4.0) * 1.7;
        spot(puff, b.x + (r(2) - 0.5) * 90.0 * v * b.size, line - (60.0 + r(3) * 190.0) * v * b.size, size, size, alpha(mix(b.color, WHITE, 0.35), 1.0 - u));
    }
}

/// a soft round spot, `w` by `h` and centred
fn spot(puff: &Texture2D, x: f32, y: f32, w: f32, h: f32, color: Color) {
    draw_texture_ex(puff, x - w / 2.0, y - h / 2.0, color, DrawTextureParams { dest_size: Some(vec2(w, h)), ..Default::default() });
}

/// Weather over `area` at `t` seconds since the app started; white on a dark
/// picture, grey on a light one.
pub fn draw_air(effect: AirEffect, t: f32, area: Rect, light: bool, puff: &Texture2D) {
    let air = if light { rgb(0x7C8794) } else { WHITE };
    // the same amount of weather to the square inch, whatever the window
    let many = |per_screen: f32| (per_screen * (area.w * area.h / (1440.0 * 716.0)).clamp(0.3, 4.0)) as u32;
    match effect {
        AirEffect::None => {}
        AirEffect::Mist => {
            for i in 0..4 {
                let k = i as f32;
                let period = 34.0 + k * 9.0;
                let there = 0.5 - 0.5 * ((t + k * 11.0) / period * PI).cos();
                let x = area.x + area.w * (0.2 + hash(i * 71 + 1) * 0.6 + (there - 0.5) * 0.65);
                let y = area.y + area.h * (0.92 - k * 0.17);
                spot(puff, x, y, area.w * 1.8, area.h * 0.56, alpha(air, 0.32 - k * 0.05));
            }
        }
        AirEffect::Rain => {
            for i in 0..many(90.0) {
                let r = |k: u32| hash(i * 913 + k);
                let length = 34.0 + r(3) * 46.0;
                let travel = area.h + 120.0;
                let fallen = (t / (0.8 + r(5) * 0.6) + r(6)).fract() * travel;
                let lean = 26.0 / travel;
                let (x, y) = (area.x + r(1) * (area.w + 40.0) - fallen * lean, area.y - 90.0 + fallen);
                let (from, to) = (y.max(area.y), (y + length).min(area.y + area.h));
                if from < to {
                    let drop = |y2: f32| alpha(air, (0.2 + r(4) * 0.3) * ((y2 - y) / length));
                    wash(Rect::new(x, from, 1.0 + r(2).round(), to - from), [drop(from), drop(from), drop(to), drop(to)]);
                }
            }
        }
        AirEffect::Snow => {
            for i in 0..many(60.0) {
                let r = |k: u32| hash(i * 331 + k);
                let size = 4.0 + r(2) * 7.0;
                let down = (t / (9.0 + r(5) * 10.0) + r(6)).fract();
                let sway = (t * (0.3 + r(7) * 0.4) + r(8) * TAU).sin() * 14.0;
                let y = area.y + down * (area.h + size) - size;
                let settling = 1.0 - smooth(area.y + area.h - 26.0, area.y + area.h - 6.0, y);
                let x = area.x + r(1) * area.w * 1.04 - area.w * 0.04 + down * 46.0 + sway;
                spot(puff, x, y, size * 1.5, size * 1.5, alpha(air, (0.45 + r(4) * 0.45) * settling));
            }
        }
    }
}

/// the soft round spot mist, snow and dust are made of
pub fn make_puff() -> Texture2D {
    const SIZE: u16 = 128;
    let mut bytes = Vec::with_capacity(SIZE as usize * SIZE as usize * 4);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let from_middle = |v: u16| (v as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let near = 1.0 - smooth(0.0, 1.0, from_middle(x).hypot(from_middle(y)));
            bytes.extend([255, 255, 255, (near * 255.0) as u8]);
        }
    }
    let texture = Texture2D::from_rgba8(SIZE, SIZE, &bytes);
    texture.set_filter(FilterMode::Linear);
    texture
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::{read_midi, MidiOptions};

    #[test]
    fn effects_follow_the_music_but_not_a_jump() {
        let score = read_midi(include_bytes!("../../assets/canon-mids/canon_per_3_violini_e_basso.mid"), &MidiOptions::default()).unwrap();
        let first = score.notes.iter().map(|n| n.t).fold(f32::MAX, f32::min);
        let mut fx = NoteEffects::default();
        assert_eq!(fx.begun(&score, first - 0.01).count(), 0, "the first frame only finds its place");
        assert!(fx.begun(&score, first + 0.01).count() > 0);
        assert_eq!(fx.begun(&score, first + 60.0).count(), 0, "skipping ahead is not playing");
        assert_eq!(fx.begun(&score, first).count(), 0, "nor is going back");
    }
}
