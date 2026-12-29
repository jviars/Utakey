//! The colours of the notes. The page, its controls and the sheet music take
//! theirs from the theme, in `theme.rs`. Only the space the notes fall through
//! has its own, from the wallpaper: each brings its darkest shade and two hand
//! colours that read well on it.

use macroquad::prelude::Color;

use crate::midi::Hand;
use crate::render::gfx::{mix, rgb};
use crate::render::theme::theme;

/// black, whatever the theme: the black keys, and words on something light
pub const JET: Color = rgb(0x0F0F10);
/// here and now, unless a theme has another colour for it
pub const LIME: Color = rgb(0xCDFF0B);
/// words and lines on a dark wallpaper
pub const CREAM: Color = rgb(0xFFF8EC);

/// how strongly the quieter words are printed
pub const SOFT: f32 = 0.62;

/// the colours of the notes and of the wallpaper behind them
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Palette {
    /// the wallpaper's darkest shade, or white if it is a light one
    pub ground: Color,
    pub left: Color,
    pub right: Color,
}

impl Palette {
    pub const fn new(ground: u32, left: u32, right: u32) -> Self {
        Palette { ground: rgb(ground), left: rgb(left), right: rgb(right) }
    }

    pub fn hand(&self, hand: Hand) -> Color {
        match hand {
            Hand::L => self.left,
            Hand::R => self.right,
        }
    }

    pub fn is_light(&self) -> bool {
        self.ground.r + self.ground.g + self.ground.b > 1.5
    }

    /// what reads on the wallpaper
    pub fn line(&self) -> Color {
        if self.is_light() { JET } else { CREAM }
    }

    /// both hands in one colour are told apart by their shape: the left is
    /// drawn hollow
    pub fn one_colour(&self) -> bool {
        self.left == self.right
    }

    /// a note, or a key, while it sounds
    pub fn sounding(&self, hand: Hand) -> Color {
        if self.one_colour() { theme().accent } else { self.hand(hand) }
    }
}

/// a hand colour made for a dark picture, deep enough to be seen on white
pub fn on_white(c: Color) -> Color {
    rich(c, 0.47, 0.9)
}

/// does black read better on this than white?
pub fn is_pale(c: Color) -> bool {
    c.r * 0.299 + c.g * 0.587 + c.b * 0.114 > 0.55
}

/// The same colour, richer: `k` of 0 keeps it, 1 is fully saturated at
/// lightness `l`. Greens and blues are held back, they shout sooner.
pub fn rich(c: Color, l: f32, k: f32) -> Color {
    let (hi, lo) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let d = hi - lo;
    // black, white and the greys have no hue to make richer
    if d < 0.03 {
        return c;
    }
    let sector = if hi == c.r {
        ((c.g - c.b) / d).rem_euclid(6.0)
    } else if hi == c.g {
        (c.b - c.r) / d + 2.0
    } else {
        (c.r - c.g) / d + 4.0
    };
    let strength = if sector > 1.5 && sector < 5.0 { 0.5 } else { 0.85 } * l.min(1.0 - l);
    let channel = |n: f32| {
        let q = (n + sector * 2.0) % 12.0;
        l - strength * (q - 3.0).min(9.0 - q).clamp(-1.0, 1.0)
    };
    mix(c, Color::new(channel(0.0), channel(8.0), channel(4.0), c.a), k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greys_stay_grey() {
        assert_eq!(rich(JET, 0.6, 1.0), JET);
        assert_eq!(rich(CREAM, 0.6, 0.0), CREAM);
    }

    #[test]
    fn richer_keeps_the_hue() {
        let coral = rgb(0xFF9C7D);
        assert_eq!(rich(coral, 0.6, 0.0), coral);
        let full = rich(coral, 0.5, 1.0);
        assert!(full.r > full.g && full.g > full.b, "still a coral: {full:?}");
        assert!(full.r - full.b > coral.r - coral.b, "and a stronger one");
    }
}
