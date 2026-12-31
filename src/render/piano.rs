//! The 88-key piano along the bottom of the screen.

use macroquad::prelude::*;

use crate::labels::{label_for, LabelKind};
use crate::midi::{Hand, Score};
use crate::render::gfx::{alpha, fade, rgb, wash, Shape};
use crate::render::palette::{rich, Palette, JET, SOFT};
use crate::render::words::{letters_last, Fonts, Weight};
use crate::render::theme::{theme, written_on};

pub const LOWEST: u8 = 21; // A0
pub const HIGHEST: u8 = 108; // C8
/// all of them
pub const WHOLE: (u8, u8) = (LOWEST, HIGHEST);
/// black keys reach this far down the whites
const BLACK_REACH: f32 = 0.61;

pub fn is_black(p: u8) -> bool {
    matches!(p % 12, 1 | 3 | 6 | 8 | 10)
}

fn whites_below(p: u8) -> f32 {
    (0..p).filter(|p| !is_black(*p)).count() as f32
}

/// The keys these notes need. Both ends are where a group of black keys is
/// whole, and there are never so few that it no longer looks like a piano.
pub fn keys_for(score: &Score) -> (u8, u8) {
    const LEAST: u8 = 36;
    let notes = || score.notes.iter().map(|n| n.p.clamp(LOWEST, HIGHEST));
    let (Some(mut low), Some(mut high)) = (notes().min(), notes().max()) else { return WHOLE };
    while high - low < LEAST {
        // towards the middle, where there is more to play
        if low > LOWEST && (low as u16 + high as u16 > 120 || high == HIGHEST) { low -= 1 } else { high += 1 }
    }
    let low = (LOWEST..=low).rev().find(|p| matches!(p % 12, 0 | 5)).unwrap_or(LOWEST);
    let high = (high..=HIGHEST).find(|p| matches!(p % 12, 4 | 11)).unwrap_or(HIGHEST);
    (low, high)
}

/// Where every key sits, recomputed when the window changes.
#[derive(Clone)]
pub struct PianoLayout {
    pub rect: Rect,
    /// y of the top of the keys — the line notes fall towards
    pub top: f32,
    pub white_w: f32,
    /// the lowest and the highest there are. The others would go on to
    /// either side of them
    pub keys: (u8, u8),
    /// left edge and width per pitch
    pub x: [f32; 128],
    pub w: [f32; 128],
}

impl PianoLayout {
    /// the keyboard across the bottom of the window
    pub fn new(screen_w: f32, screen_h: f32, keys: (u8, u8)) -> Self {
        // never so tall that the keys look like planks
        let whites = whites_below(keys.1 + 1) - whites_below(keys.0);
        let h = (screen_h * 0.205).clamp(96.0, 300.0).min(screen_w / whites * 9.0);
        Self::among(Rect::new(0.0, screen_h - h, screen_w, h), keys)
    }

    pub fn fit(rect: Rect) -> Self {
        Self::among(rect, WHOLE)
    }

    fn among(rect: Rect, keys: (u8, u8)) -> Self {
        let whites = whites_below(keys.1 + 1) - whites_below(keys.0);
        let white_w = rect.w / whites;
        let mut x = [0f32; 128];
        let mut w = [white_w; 128];
        let mut next = rect.x - (whites_below(keys.0) - whites_below(LOWEST)) * white_w;
        for p in LOWEST..=HIGHEST {
            if is_black(p) {
                w[p as usize] = white_w * 0.6;
                x[p as usize] = next - white_w * 0.3;
            } else {
                x[p as usize] = next;
                next += white_w;
            }
        }
        PianoLayout { rect, top: rect.y, white_w, keys, x, w }
    }

    /// the keys that are there, from the left
    pub fn all(&self) -> std::ops::RangeInclusive<u8> {
        self.keys.0..=self.keys.1
    }

    pub fn centre(&self, p: u8) -> f32 {
        self.x[p as usize] + self.w[p as usize] / 2.0
    }

    /// which key is at a screen position, if any — for clicking the piano
    pub fn key_at(&self, px: f32, py: f32) -> Option<u8> {
        if !self.rect.contains(vec2(px, py)) {
            return None;
        }
        let over = |p: &u8| (self.x[*p as usize]..self.x[*p as usize] + self.w[*p as usize]).contains(&px);
        // blacks first: they sit on top
        let on_black = py < self.top + self.rect.h * BLACK_REACH;
        self.all().filter(|p| is_black(*p) && on_black).find(over).or_else(|| self.all().filter(|p| !is_black(*p)).find(over))
    }
}

/// The visible state of one key for a frame.
#[derive(Clone, Copy)]
pub struct KeyLight {
    /// 0..1
    pub on: f32,
    /// the hand whose colour it wears; keys you hold yourself are lime
    pub hand: Option<Hand>,
}

pub type KeyLights = [Option<KeyLight>; 128];

/// what to write on the keys
pub struct KeyWords<'a> {
    pub fonts: &'a Fonts,
    pub kind: LabelKind,
    pub key_sig: i8,
}

/// Draw the keyboard: white and black, with thin lines between the keys.
/// Those that sound are filled with the colour of their hand.
pub fn draw_keyboard(layout: &PianoLayout, lights: &KeyLights, palette: &Palette, words: Option<&KeyWords>) {
    letters_last(|| draw_keys(layout, lights, palette, words));
}

fn draw_keys(layout: &PianoLayout, lights: &KeyLights, palette: &Palette, words: Option<&KeyWords>) {
    let Rect { x: left, y: top, w: wide, h: kh } = layout.rect;
    let s = kh / 184.0;
    let between = rgb(0xD6D6DA);
    let light = |p: u8| lights[p as usize].filter(|l| l.on > 0.01);
    let color = |l: &KeyLight| l.hand.map(|h| palette.sounding(h)).unwrap_or(theme().accent);
    let edge = |c: Color| if c == theme().accent { theme().accent_edge } else { rich(c, 0.42, 1.0) };

    // paper white would glare under a dark picture
    let dark = !palette.is_light();
    let ivory = if dark { rgb(0xF7F5F0) } else { WHITE };
    draw_rectangle(left, top, wide, kh, between);

    let gap = (layout.white_w * 0.02).clamp(0.4, 0.75);
    let round = (6.0 * s).min(layout.white_w * 0.2);
    for p in layout.all().filter(|p| !is_black(*p)) {
        let rect = Rect::new(layout.x[p as usize] + gap, top, layout.white_w - gap * 2.0, kh - 1.0);
        let key = Shape::radii(rect, 0.0, round);
        let lit = light(p);
        key.fill(ivory);
        // the front edge catches less light
        key.cut(top + kh - 5.0 * s, f32::MAX).fill(if dark { rgb(0xE6E3DC) } else { rgb(0xEDEDEF) });
        if let Some(l) = lit {
            let c = color(&l);
            key.fill(fade(c, l.on));
            key.outline((1.5 * s).max(1.0), fade(edge(c), l.on));
        }

        let Some(words) = words else { continue };
        let struck = lit.is_some_and(|l| l.on > 0.5);
        let written = match words.kind {
            LabelKind::None => (p == 60).then(|| "C4".to_string()),
            kind => label_for(kind, p, words.key_sig, None),
        };
        let name = if struck { written.or_else(|| label_for(LabelKind::English, p, words.key_sig, None)) } else { written };
        let size = (12.5 * s).min(rect.w * 0.56);
        if let Some(name) = name.filter(|_| size >= 6.0) {
            let size = size * (rect.w * 0.9 / words.fonts.width(&name, size, Weight::Medium)).min(1.0);
            let ink = lit.filter(|_| struck).map_or(JET, |l| written_on(color(&l)));
            let (weight, strength) = if struck { (Weight::Semi, 1.0) } else { (Weight::Regular, SOFT) };
            words.fonts.centred(&name, rect.x + rect.w / 2.0, top + kh - 18.0 * s, size, weight, alpha(ink, strength));
        }
    }

    if dark {
        // they go in under the edge of the picture
        let h = 26.0 * s;
        let (none, some) = (Color::new(0.0, 0.0, 0.0, 0.0), Color::new(0.0, 0.0, 0.0, 0.24));
        wash(Rect::new(left, top, wide, h), [some, some, none, none]);
    }

    let tall = kh * BLACK_REACH;
    for p in layout.all().filter(|p| is_black(*p)) {
        let key = Shape::radii(Rect::new(layout.x[p as usize], top, layout.w[p as usize], tall), 0.0, (4.0 * s).min(layout.w[p as usize] * 0.25));
        key.fill(JET);
        if let Some(l) = light(p) {
            key.fill(fade(color(&l), l.on));
            key.outline((1.5 * s).max(1.0), fade(edge(color(&l)), l.on));
        }
    }

    // the line the notes land on
    draw_rectangle(left, top - 1.0, wide, 2.0, JET);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_eighty_eight_keys_fit_the_width() {
        let layout = PianoLayout::fit(Rect::new(10.0, 100.0, 1040.0, 92.0));
        assert_eq!(layout.x[LOWEST as usize], 10.0);
        let last = HIGHEST as usize;
        assert!((layout.x[last] + layout.w[last] - 1050.0).abs() < 0.01);
        // the black key between C4 and D4 straddles the line between them
        let edge = layout.x[62];
        assert!((layout.centre(61) - edge).abs() < 0.01);
    }

    #[test]
    fn some_of_the_keys_fill_the_width_as_well() {
        let layout = PianoLayout::new(1000.0, 800.0, (48, 83));
        assert!(layout.x[48].abs() < 0.01 && (layout.x[83] + layout.w[83] - 1000.0).abs() < 0.01);
        // the others go on to either side, where nobody sees them
        assert!(layout.x[47] < 0.0 && (layout.x[84] - 1000.0).abs() < 0.01);
        assert_eq!(layout.key_at(1.0, 799.0), Some(48));
    }

    #[test]
    fn a_piece_gets_whole_groups_of_keys_and_never_too_few() {
        let of = |pitches: &[u8]| {
            let mut score = crate::midi::read_midi(include_bytes!("../../assets/canon-mids/canon_per_3_violini_e_basso.mid"), &Default::default()).unwrap();
            let one = score.notes[0].clone();
            score.notes = pitches.iter().map(|p| crate::midi::Note { p: *p, ..one.clone() }).collect();
            keys_for(&score)
        };
        for (pitches, least) in [(&[60u8, 64, 67][..], 36), (&[21, 108], 87), (&[21, 23], 36), (&[106, 108], 36), (&[37, 85], 48)] {
            let (low, high) = of(pitches);
            assert!(low <= pitches[0] && high >= *pitches.last().unwrap() && high - low >= least, "{pitches:?} {low} {high}");
            assert!(!is_black(low) && !is_black(high));
        }
        assert_eq!(of(&[]), WHOLE);
    }

    #[test]
    fn the_mouse_finds_black_keys_first() {
        let layout = PianoLayout::fit(Rect::new(0.0, 100.0, 1040.0, 100.0));
        let on_c_sharp = layout.centre(61);
        assert_eq!(layout.key_at(on_c_sharp, 110.0), Some(61));
        assert!(!is_black(layout.key_at(on_c_sharp, 190.0).unwrap()), "below the black keys only whites remain");
        assert_eq!(layout.key_at(on_c_sharp, 90.0), None);
    }
}
