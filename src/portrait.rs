//! What stands for a piece wherever it is listed: a ball of colour folded by
//! its opening notes, how busy it is from beginning to end, and its music on
//! paper. Made the first time a piece is in sight, one a frame, and kept.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use macroquad::prelude::*;

use crate::library::PieceEntry;
use crate::midi::{Hand, Score};
use crate::render::gfx::{alpha, fill, rgb, smooth};
use crate::render::sheet::SheetRenderer;
use crate::render::sheet_model::engrave;
use crate::render::theme::theme;

pub struct Portrait {
    pub wave: Wave,
    pub sheet: RefCell<SheetRenderer>,
    orbs: [(f32, Texture2D); 2],
}

/// the sizes a ball of colour is shown at, in points
const ORBS: [f32; 2] = [32.0, 52.0];

impl Portrait {
    pub fn new(score: &Score, colours: usize) -> Self {
        // the tune is what tells pieces apart; a bass begins like any other
        let tune = score.notes.iter().any(|n| n.hand == Hand::R);
        let mut first: Vec<_> = score.notes.iter().filter(|n| !tune || n.hand == Hand::R).map(|n| (n.t, n.p)).collect();
        first.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let opening: [u8; 5] = std::array::from_fn(|i| first.get(i % first.len().max(1)).map_or(60, |n| n.1));
        let orbs = ORBS.map(|size| {
            let pixels = (size * screen_dpi_scale()).round() as u16;
            let texture = Texture2D::from_rgba8(pixels, pixels, &orb(pixels as usize, &opening, ORB_COLOURS[colours % ORB_COLOURS.len()]));
            texture.set_filter(FilterMode::Linear);
            (size, texture)
        });
        Portrait { wave: Wave::of(score), sheet: RefCell::new(SheetRenderer::new(engrave(score))), orbs }
    }

    pub fn draw_orb(&self, x: f32, y: f32, size: f32, strength: f32) {
        let (_, texture) = self.orbs.iter().find(|(made, _)| *made >= size).unwrap_or(&self.orbs[1]);
        draw_texture_ex(texture, x, y, alpha(WHITE, strength), DrawTextureParams { dest_size: Some(vec2(size, size)), ..Default::default() });
    }
}

/// the ball of a piece that hasn't been read yet, or can't be
pub fn draw_orb(portrait: Option<&Portrait>, x: f32, y: f32, size: f32) {
    match portrait {
        Some(portrait) => portrait.draw_orb(x, y, size, 1.0),
        None => fill(x, y, size, size, size / 2.0, theme().chosen),
    }
}

#[derive(Default)]
pub struct Portraits {
    /// `None` for a piece whose file is gone
    made: HashMap<String, Option<Rc<Portrait>>>,
    pub busy: bool,
}

impl Portraits {
    pub fn get(&self, id: &str) -> Option<Option<Rc<Portrait>>> {
        self.made.get(id).cloned()
    }

    pub fn keep(&mut self, id: &str, portrait: Option<Portrait>) {
        self.made.insert(id.to_string(), portrait.map(Rc::new));
    }

    pub fn forget(&mut self, id: &str) {
        self.made.remove(id);
    }
}

// ---- the ball ----

/// from the darkest fold to the lightest
const ORB_COLOURS: [[u32; 4]; 9] = [
    [0x0A5A3A, 0x35B85C, 0xCDFF0B, 0xF7FFD6],
    [0x272A8F, 0x5A6DFF, 0xA8C5FF, 0xF2F5FF],
    [0xB4500A, 0xFF962B, 0xFFD56A, 0xFFF7DF],
    [0x0A5B77, 0x2DB2C7, 0xA5EAEA, 0xF1FFFD],
    [0xA21356, 0xFF5B98, 0xFFB2CB, 0xFFF1F6],
    [0x6A20A7, 0xAF5AFF, 0xDFB6FF, 0xFBF2FF],
    [0x9A1B1B, 0xF24E2A, 0xFFAE88, 0xFFF2E8],
    [0x8A6900, 0xE2B70D, 0xFFE878, 0xFFFCE4],
    [0x0D4E89, 0x3C99E8, 0xFFC8A2, 0xFFF4EA],
];

/// Which colours a piece wears. It is always the same ones, and no two pieces
/// share them until all are taken. The first belong to the Canon.
pub fn colours_of(id: &str, pieces: &[PieceEntry]) -> usize {
    let others = ORB_COLOURS.len() - 1;
    let mut order: Vec<&PieceEntry> = pieces.iter().filter(|p| p.path.is_some()).collect();
    order.sort_by(|a, b| a.added_at.total_cmp(&b.added_at).then_with(|| a.id.cmp(&b.id)));
    let mut taken = vec![false; others];
    for piece in order {
        let likes = piece.id.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % others;
        let gets = (0..others).map(|i| (likes + i) % others).find(|i| !taken[*i]).unwrap_or(likes);
        taken[gets] = true;
        if piece.id == id {
            return gets + 1;
        }
    }
    0
}

/// Cloth folded by the pitches a piece opens with, lit like a ball. Gives the
/// pixels of a square picture with a clear ground.
fn orb(size: usize, opening: &[u8; 5], colours: [u32; 4]) -> Vec<u8> {
    const FINE: usize = 3;
    let turns = opening.map(|p| (p as f32 - 60.0) * 0.61);
    let (sin, cos) = turns[0].sin_cos();
    // light is mixed as light, not as numbers on a screen
    let stops: Vec<[f32; 3]> = colours.iter().map(|c| rgb(*c)).map(|c| [c.r, c.g, c.b].map(|v| v.powf(2.2))).collect();
    let places = [0.0, 0.36, 0.74, 1.0];
    let color = |u: f32, v: f32| {
        let (mut x, mut y) = ((u * cos - v * sin) * 1.15, (u * sin + v * cos) * 1.15);
        for i in 1..5 {
            let k = i as f32;
            (x, y) = (x + 0.62 / k * (k * 1.55 * y + turns[i] + k).sin(), y + 0.62 / k * (k * 1.45 * x + turns[(i + 2) % 5]).cos());
        }
        let broad = 0.5 + 0.5 * (2.1 * x + 1.2 * y).sin();
        let crease = (1.5 * x - 2.2 * y + turns[1]).sin().abs().powf(0.6);
        let t = smooth(0.0, 1.0, 0.72 * broad + 0.38 * (1.0 - crease) - 0.04);
        let after = places.partition_point(|p| *p <= t).clamp(1, 3);
        let along = (t - places[after - 1]) / (places[after] - places[after - 1]);
        let round = 1.0 - 0.16 * u.hypot(v).min(1.0).powi(4);
        let shine = 0.06 * (-((u + 0.35).powi(2) + (v + 0.45).powi(2)) * 5.0).exp();
        std::array::from_fn::<f32, 3, _>(|c| ((stops[after - 1][c] + (stops[after][c] - stops[after - 1][c]) * along) * round + shine).clamp(0.0, 1.0).powf(1.0 / 2.2))
    };
    let mut out = Vec::with_capacity(size * size * 4);
    let across = |pixel: usize, part: usize| ((pixel * FINE + part) as f32 + 0.5) / (size * FINE) as f32 * 2.0 - 1.0;
    for row in 0..size {
        for column in 0..size {
            let (mut sum, mut inside) = ([0.0; 3], 0);
            for part in 0..FINE * FINE {
                let (u, v) = (across(column, part % FINE), across(row, part / FINE));
                let c = color(u, v);
                (0..3).for_each(|i| sum[i] += c[i]);
                inside += (u.hypot(v) <= 1.0) as usize;
            }
            let parts = (FINE * FINE) as f32;
            out.extend(sum.map(|s| (s / parts * 255.0).round() as u8));
            out.push((inside as f32 / parts * 255.0).round() as u8);
        }
    }
    out
}

// ---- the wave ----

/// How busy a piece is from its first moment to its last. Loudness comes from
/// how many notes sound at once, how high they are, and in which hand.
pub struct Wave(Vec<f32>);

impl Wave {
    pub fn of(score: &Score) -> Self {
        const FINE: usize = 720;
        let mut fine = vec![0.0f32; FINE];
        let length = score.duration.max(0.1);
        for n in &score.notes {
            let (from, to) = (n.t / length * FINE as f32, (n.t + n.d.min(1.5)) / length * FINE as f32);
            let weight = if n.hand == Hand::L { 0.55 } else { 1.0 } * (1.0 + (n.p as f32 - 60.0) / 40.0).max(0.1);
            let last = (to as usize).min(FINE - 1);
            for (i, moment) in fine.iter_mut().enumerate().take(last + 1).skip(from as usize) {
                *moment += weight * (to.min(i as f32 + 1.0) - from.max(i as f32)).max(0.0);
            }
        }
        Wave(fine)
    }

    /// the same in `count` steps, each 0..1
    fn steps(&self, count: usize) -> Vec<f32> {
        let count = count.max(1);
        let steps: Vec<f32> = (0..count)
            .map(|i| {
                let from = i * self.0.len() / count;
                let to = ((i + 1) * self.0.len() / count).clamp(from + 1, self.0.len());
                self.0[from.min(to - 1)..to].iter().sum::<f32>() / (to - from) as f32
            })
            .collect();
        // a single crash of chords mustn't flatten all the rest
        let mut sorted = steps.clone();
        sorted.sort_by(f32::total_cmp);
        let most = sorted[(count - 1) * 97 / 100].max(0.0001);
        steps.into_iter().map(|s| (s / most).min(1.0)).collect()
    }

    /// thin bars `step` apart across `rect`, black as far as `played`
    pub fn draw(&self, rect: Rect, step: f32, played: f32, strength: f32) {
        let count = (rect.w / step) as usize;
        for (i, height) in self.steps(count).into_iter().enumerate() {
            let wide = step * 0.5;
            let tall = (height * rect.h).max(wide);
            let color = if (i as f32 + 0.5) / count as f32 <= played { theme().ink } else { theme().idle };
            fill(rect.x + i as f32 * step, rect.y + (rect.h - tall) / 2.0, wide, tall, wide / 2.0, alpha(color, strength));
        }
    }
}

/// when the stretch of `width` seconds with the most notes in it begins
pub fn busiest_moment(score: &Score, width: f32) -> f32 {
    let mut starts: Vec<f32> = score.notes.iter().map(|n| n.t).collect();
    starts.sort_by(f32::total_cmp);
    let count = |from: f32| starts.partition_point(|t| *t < from + width) - starts.partition_point(|t| *t < from);
    let mut best = (0, 0.0);
    for &from in &starts {
        let notes = count(from);
        if notes > best.0 {
            best = (notes, from);
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::{read_midi, MidiOptions};

    fn canon() -> Score {
        read_midi(include_bytes!("../assets/canon-mids/canon_per_3_violini_e_basso.mid"), &MidiOptions::default()).unwrap()
    }

    #[test]
    fn a_wave_fits_any_width() {
        let wave = Wave::of(&canon());
        for count in [1, 2, 80, 134, 700, 1500] {
            let steps = wave.steps(count);
            assert_eq!(steps.len(), count);
            assert!(steps.iter().all(|s| (0.0..=1.0).contains(s)));
        }
        // the Canon begins with the cello alone
        let steps = wave.steps(100);
        assert!(steps[1] < 0.4 && steps[50] > 0.6, "{} then {}", steps[1], steps[50]);
    }

    #[test]
    fn a_ball_is_round() {
        let pixels = orb(20, &[78, 76, 74, 73, 71], ORB_COLOURS[0]);
        assert_eq!(pixels.len(), 20 * 20 * 4);
        assert_eq!((pixels[3], pixels[(10 * 20 + 10) * 4 + 3]), (0, 255));
    }

    #[test]
    fn pieces_keep_apart_in_colour() {
        let mut library = crate::library::Library::default();
        let entry = |id: &str, at: f64| {
            let json = serde_json::json!({ "id": id, "path": "x.mid", "title": id, "subtitle": "", "duration": 1.0, "total_bars": 1, "furthest_second": 0.0, "furthest_bar": 0, "last_played": null, "added_at": at });
            serde_json::from_value::<PieceEntry>(json).unwrap()
        };
        library.pieces = (0..8).map(|i| entry(&format!("file.{i}"), i as f64)).collect();
        let mut worn: Vec<usize> = library.pieces.iter().map(|p| colours_of(&p.id, &library.pieces)).collect();
        worn.sort();
        assert_eq!(worn, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(colours_of("bundled.canon", &library.pieces), 0);
    }
}
