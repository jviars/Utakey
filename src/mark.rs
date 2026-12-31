//! The mark of the app: at the side of Home, and larger in Settings.

use macroquad::prelude::*;

use crate::render::palette::JET;
use crate::render::theme::theme;

const MARK: &[u8] = include_bytes!("../assets/branding/mark.png");

/// It is shrunk once, with care, to each exact size it is shown at, which keeps
/// the thin gaps in it sharp.
#[derive(Default)]
pub struct Mark(Vec<((u32, [u8; 3]), Texture2D)>);

impl Mark {
    /// `x` is its middle, `y` its top; gives how wide it is
    pub fn draw(&mut self, x: f32, y: f32, h: f32) -> f32 {
        let tall = (h * screen_dpi_scale()).round().max(1.0) as u32;
        let ink = theme().ink;
        let ink = [ink.r, ink.g, ink.b].map(|v| (v * 255.0).round() as u8);
        // from one theme to another there are many inks on the way
        if self.0.len() > 4 {
            self.0.clear();
        }
        let at = self.0.iter().position(|(made, _)| *made == (tall, ink)).unwrap_or_else(|| {
            let mark = ::image::load_from_memory(MARK).expect("the app's own mark").into_rgba8();
            let wide = (mark.width() * tall + mark.height() / 2) / mark.height();
            let mut small = ::image::imageops::resize(&mark, wide, tall, ::image::imageops::FilterType::Lanczos3);
            // what is black in it is in the ink of the page; the lime stays
            for pixel in small.pixels_mut().filter(|_| theme().ink != JET) {
                let [r, g, b, _] = pixel.0;
                let colourful = (r.max(g).max(b) - r.min(g).min(b)) as f32 / 255.0;
                for (part, ink) in pixel.0.iter_mut().zip(ink) {
                    *part = (*part as f32 + ink as f32 * (1.0 - colourful) * (1.0 - *part as f32 / 255.0)).min(255.0) as u8;
                }
            }
            self.0.push(((tall, ink), Texture2D::from_rgba8(wide as u16, tall as u16, small.as_raw())));
            self.0.len() - 1
        });
        let mark = &self.0[at].1;
        let w = h * mark.width() / mark.height();
        draw_texture_ex(mark, (x - w / 2.0).round(), y, WHITE, DrawTextureParams { dest_size: Some(vec2(w, h)), ..Default::default() });
        w
    }
}
