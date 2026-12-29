//! Setting type. Sharps, flats and naturals come from the music font, since
//! the interface font hasn't got them.

use macroquad::prelude::*;

use super::gfx::pixels_per_point;

#[derive(Clone, Copy, PartialEq)]
pub enum Weight {
    Regular,
    Medium,
    /// titles, and whatever is chosen
    Semi,
}

#[derive(Clone)]
pub struct Fonts {
    pub regular: Font,
    pub medium: Font,
    pub music: Font,
}

/// Letters are drawn from a copy at least twice their size, so they can sit
/// between pixels without going soft. The library counts the window's own
/// pixels by itself, even when something else is being drawn on.
fn raster(size: f32) -> (u16, f32) {
    let finer = pixels_per_point().clamp(2.0, 4.0) / screen_dpi_scale();
    let pixels = (size * finer).round().max(1.0);
    (pixels as u16, size / pixels)
}

/// how much nearer to each other the letters of a title stand
fn closer(size: f32, weight: Weight) -> f32 {
    match weight {
        Weight::Semi => -size * ((size - 12.0) * 0.0018).clamp(0.0, 0.03),
        _ => 0.0,
    }
}

/// one glyph of the music font, sized so that an em is exactly `em` tall
pub fn glyph(font: &Font, ch: char, x: f32, y: f32, em: f32, color: Color) {
    let (font_size, font_scale) = raster(em);
    draw_text_ex(ch.encode_utf8(&mut [0; 4]), x, y, TextParams { font: Some(font), font_size, font_scale, color, ..Default::default() });
}

fn is_accidental(c: char) -> bool {
    matches!(c, '♯' | '♭' | '♮')
}

/// the text in stretches that share a font
fn runs(text: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let music = is_accidental(rest.chars().next()?);
        let end = rest.find(|c| is_accidental(c) != music).unwrap_or(rest.len());
        let (run, after) = rest.split_at(end);
        rest = after;
        Some((run, music))
    })
}

impl Fonts {
    fn face(&self, weight: Weight) -> &Font {
        match weight {
            Weight::Regular => &self.regular,
            Weight::Medium | Weight::Semi => &self.medium,
        }
    }

    pub fn width(&self, text: &str, size: f32, weight: Weight) -> f32 {
        let (font_size, font_scale) = raster(size);
        let set: f32 = runs(text)
            .map(|(run, music)| {
                let font = if music { &self.music } else { self.face(weight) };
                measure_text(run, Some(font), font_size, font_scale).width
            })
            .sum();
        set + closer(size, weight) * text.chars().count() as f32
    }

    /// `y` is the line the letters stand on. Returns how wide the text was
    pub fn draw(&self, text: &str, x: f32, y: f32, size: f32, weight: Weight, color: Color) -> f32 {
        let (font_size, font_scale) = raster(size);
        let closer = closer(size, weight);
        let mut at = x;
        for (run, music) in runs(text) {
            // accidentals are drawn around their middle, letters above the line
            let (font, lift) = if music { (&self.music, size * 0.34) } else { (self.face(weight), 0.0) };
            let set = |run: &str, at: f32| draw_text_ex(run, at, y - lift, TextParams { font: Some(font), font_size, font_scale, color, ..Default::default() }).width;
            if weight != Weight::Semi {
                at += set(run, at);
                continue;
            }
            // a second impression a hair to the side makes the letters bolder
            for letter in run.split_inclusive(|_| true) {
                set(letter, at + size * 0.026);
                at += set(letter, at) + closer;
            }
        }
        at - x
    }

    /// centred on `cx`, and vertically on `cy` by the height of the capitals
    pub fn centred(&self, text: &str, cx: f32, cy: f32, size: f32, weight: Weight, color: Color) {
        let width = self.width(text, size, weight);
        self.draw(text, cx - width / 2.0, cy + size * 0.36, size, weight, color);
    }

    /// the text, or as much of it as fits followed by an ellipsis
    pub fn fit(&self, text: &str, size: f32, weight: Weight, room: f32) -> String {
        if self.width(text, size, weight) <= room {
            return text.to_string();
        }
        let mut kept: String = text.to_string();
        while kept.pop().is_some() {
            let short = format!("{}…", kept.trim_end());
            if self.width(&short, size, weight) <= room {
                return short;
            }
        }
        String::new()
    }

    /// the text broken into lines no wider than `room`
    pub fn wrap(&self, text: &str, size: f32, weight: Weight, room: f32) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for word in text.split_whitespace() {
            let longer = lines.last().map(|line| format!("{line} {word}")).filter(|line| self.width(line, size, weight) <= room);
            match (longer, lines.last_mut()) {
                (Some(longer), Some(line)) => *line = longer,
                _ => lines.push(word.to_string()),
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accidentals_are_set_apart() {
        let parts: Vec<_> = runs("Waltz in C♯ minor").collect();
        assert_eq!(parts, [("Waltz in C", false), ("♯", true), (" minor", false)]);
        assert_eq!(runs("").count(), 0);
    }
}
