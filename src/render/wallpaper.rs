//! Wallpapers: pictures bundled with the app, two that are plain gradients,
//! and any picture of your own. Everything shown is made here once and kept.

use std::collections::HashMap;
use std::path::Path;

use ::image::RgbImage;
use macroquad::prelude::*;

use crate::registry::{WallpaperDef, WallpaperSource};
use crate::render::gfx::{alpha, cover, field, rgb, smooth, Shape};
use crate::render::theme::theme;
use crate::settings::Shading;

/// a wallpaper ready to be painted into any shape
#[derive(Clone)]
pub struct Paper {
    texture: Texture2D,
    /// a gradient takes on the shape of its frame; a picture is cropped to it
    stretches: bool,
    /// white, to be tinted like the page
    blank: bool,
}

impl Paper {
    pub fn paint(&self, shape: &Shape, tint: Color) {
        let source = if self.stretches {
            Rect::new(0.0, 0.0, 1.0, 1.0)
        } else {
            cover(self.texture.width(), self.texture.height(), shape.rect.w, shape.rect.h)
        };
        let tint = if self.blank { Color { a: tint.a, ..theme().page } } else { tint };
        shape.picture(&self.texture, source, tint);
    }
}

/// Blur is kept as 0..1; at 1 it is this many points across.
pub const MOST_BLUR: f32 = 24.0;

#[derive(Default)]
pub struct Wallpapers {
    /// the one behind the player, with the blur it was made with
    shown: Option<(String, f32, Paper)>,
    /// that one again, sharp, so that dragging the blur needn't read it again
    sharp: Option<(String, RgbImage)>,
    /// small versions; `None` for a picture that couldn't be read
    small: HashMap<String, Option<Paper>>,
    made_this_frame: bool,
}

impl Wallpapers {
    pub fn begin_frame(&mut self) {
        self.made_this_frame = false;
    }

    /// drop everything made from a picture that has been replaced
    pub fn forget(&mut self, id: &str) {
        self.small.remove(id);
        if self.shown.as_ref().is_some_and(|(shown, ..)| shown == id) {
            self.shown = None;
        }
        if self.sharp.as_ref().is_some_and(|(sharp, _)| sharp == id) {
            self.sharp = None;
        }
    }

    /// the wallpaper at full size, or why its picture can't be shown
    pub fn full(&mut self, def: &WallpaperDef, blur: f32) -> Result<Paper, String> {
        if let Some((id, made_with, paper)) = &self.shown {
            // one new blur a frame keeps a dragged slider smooth
            if *id == def.id && (*made_with == blur || self.made_this_frame) {
                return Ok(paper.clone());
            }
        }
        if self.sharp.as_ref().is_none_or(|(id, _)| *id != def.id) {
            self.sharp = Some((def.id.clone(), read(&def.source)?));
        }
        let Some((_, picture)) = &self.sharp else { return Err("couldn't be read".into()) };
        let paper = Paper { texture: if blur > 0.0 { blurred(picture, blur) } else { upload(picture) }, stretches: def.source.is_gradient(), blank: matches!(def.source, WallpaperSource::Paper) };
        self.made_this_frame = true;
        self.shown = Some((def.id.clone(), blur, paper.clone()));
        Ok(paper)
    }

    /// a small version, for tiles. They are made one a frame, so the first
    /// look at eight of them doesn't hold everything up
    pub fn small(&mut self, def: &WallpaperDef) -> Option<Paper> {
        if let Some(made) = self.small.get(&def.id) {
            return made.clone();
        }
        if self.made_this_frame {
            return None;
        }
        self.made_this_frame = true;
        let paper = read(&def.source).ok().map(|picture| {
            let scale = 400.0 / picture.width() as f32;
            let small = ::image::imageops::thumbnail(&picture, 400, ((picture.height() as f32 * scale) as u32).max(1));
            Paper { texture: upload(&small), stretches: def.source.is_gradient(), blank: matches!(def.source, WallpaperSource::Paper) }
        });
        self.small.insert(def.id.clone(), paper.clone());
        paper
    }
}

fn read(source: &WallpaperSource) -> Result<RgbImage, String> {
    match source {
        WallpaperSource::Paper => Ok(RgbImage::from_pixel(8, 8, ::image::Rgb([255; 3]))),
        WallpaperSource::Moss => Ok(moss()),
        WallpaperSource::Plain => Ok(gradient(64, 1024, |_, v| {
            let (top, bottom) = (rgb(0x24282C), rgb(0x1A1D20));
            [top.r + (bottom.r - top.r) * v, top.g + (bottom.g - top.g) * v, top.b + (bottom.b - top.b) * v]
        })),
        WallpaperSource::Painting(jpeg) => ::image::load_from_memory(jpeg).map(|p| p.to_rgb8()).map_err(|e| e.to_string()),
        WallpaperSource::Picture(path) => open_picture(path),
    }
}

/// any picture file, no larger than the screen could use
pub fn open_picture(path: &Path) -> Result<RgbImage, String> {
    // by what the file holds, not by what its name ends in
    let picture = ::image::io::Reader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    let most = 3840;
    Ok(if picture.width().max(picture.height()) > most { picture.thumbnail(most, most).to_rgb8() } else { picture.to_rgb8() })
}

/// two soft lights in the undergrowth
fn moss() -> RgbImage {
    let (base, near, far) = (rgb(0x10261E), rgb(0x3F5A2C), rgb(0x1F5F49));
    gradient(1280, 720, |u, v| {
        let light = |cx: f32, cy: f32, rx: f32, ry: f32| (1.0 - ((u - cx) / rx).hypot((v - cy) / ry)).max(0.0);
        let mut c = [base.r, base.g, base.b];
        for (light, glow) in [(light(1.0, 0.85, 0.85, 1.05), far), (light(0.0, 1.0, 0.75, 0.95), near)] {
            for (channel, target) in c.iter_mut().zip([glow.r, glow.g, glow.b]) {
                *channel += (target - *channel) * light;
            }
        }
        c
    })
}

fn gradient(w: u32, h: u32, color: impl Fn(f32, f32) -> [f32; 3]) -> RgbImage {
    let mut grain = Grain(1);
    RgbImage::from_fn(w, h, |x, y| {
        let c = color((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
        ::image::Rgb(c.map(|v| grain.round(v * 255.0)))
    })
}

/// Rounds up or down at random, in proportion. A slow gradient then turns into
/// fine grain rather than visible steps.
struct Grain(u32);

impl Grain {
    fn round(&mut self, v: f32) -> u8 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (v + (self.0 >> 8) as f32 / (1u32 << 24) as f32) as u8
    }
}

fn upload(picture: &RgbImage) -> Texture2D {
    let mut bytes = Vec::with_capacity(picture.len() / 3 * 4);
    for p in picture.pixels() {
        bytes.extend([p[0], p[1], p[2], 255]);
    }
    let texture = Texture2D::from_rgba8(picture.width() as u16, picture.height() as u16, &bytes);
    texture.set_filter(FilterMode::Linear);
    texture
}

fn blurred(picture: &RgbImage, blur: f32) -> Texture2D {
    // half the size is plenty for something soft, and four times quicker
    let (w, h) = (900, (900 * picture.height() / picture.width()).max(1));
    let small = ::image::imageops::thumbnail(picture, w, h);
    // three passes of a box come out as good as a bell curve
    let radius = (blur * MOST_BLUR * h as f32 / 720.0).round().max(1.0) as usize;
    let mut pixels: Vec<[f32; 3]> = small.pixels().map(|p| p.0.map(f32::from)).collect();
    for _ in 0..3 {
        pixels = box_blur(&pixels, w as usize, radius);
        pixels = box_blur(&pixels, h as usize, radius);
    }
    let mut grain = Grain(1);
    let mut out = pixels.into_iter().map(|p| ::image::Rgb(p.map(|v| grain.round(v))));
    let mut soft = RgbImage::new(w, h);
    for pixel in soft.pixels_mut() {
        if let Some(p) = out.next() {
            *pixel = p;
        }
    }
    upload(&soft)
}

/// averages along the rows and hands the picture back turned on its side, so
/// doing it twice blurs both ways and leaves it upright
fn box_blur(pixels: &[[f32; 3]], width: usize, radius: usize) -> Vec<[f32; 3]> {
    let height = pixels.len() / width;
    let mut out = vec![[0.0; 3]; pixels.len()];
    let count = (radius * 2 + 1) as f32;
    for y in 0..height {
        let row = &pixels[y * width..(y + 1) * width];
        let at = |x: isize| row[x.clamp(0, width as isize - 1) as usize];
        let mut sum = [0.0f32; 3];
        for x in -(radius as isize)..=radius as isize {
            (0..3).for_each(|c| sum[c] += at(x)[c]);
        }
        for x in 0..width {
            out[x * height + y] = sum.map(|v| v / count);
            let (leaving, entering) = (at(x as isize - radius as isize), at((x + radius + 1) as isize));
            (0..3).for_each(|c| sum[c] += entering[c] - leaving[c]);
        }
    }
    out
}

/// the darkening laid over a wallpaper, in its own darkest shade
pub fn shade(rect: Rect, shading: Shading, dark: f32, ground: Color) {
    if dark <= 0.0 {
        return;
    }
    let at = |strength: f32| alpha(ground, (dark * strength).min(1.0));
    match shading {
        Shading::Even => Shape::new(rect, 0.0).fill(at(1.0)),
        Shading::Fade => {
            let middle = rect.y + rect.h * 0.45;
            let ends = |y: f32| {
                let away = if y < middle { (middle - y) / (rect.h * 0.45) } else { (y - middle) / (rect.h * 0.55) };
                at(0.8 + 0.45 * away)
            };
            Shape::new(rect, 0.0).fill_with(&[middle], ends);
        }
        Shading::Edges => field(rect, 40, 28, |u, v| {
            let out = ((u - 0.5) / 0.75).hypot((v - 0.58) / 0.85);
            at(0.7 + 0.6 * smooth(0.2, 1.0, out))
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blurring_keeps_the_picture_upright_and_as_bright() {
        // a bright column near the left edge of a wide picture
        let (w, h) = (12, 5);
        let pixels: Vec<[f32; 3]> = (0..w * h).map(|i| if i % w == 3 { [120.0; 3] } else { [0.0; 3] }).collect();
        let soft = box_blur(&box_blur(&pixels, w, 1), h, 1);
        let row: Vec<f32> = soft[w..w * 2].iter().map(|p| p[0].round()).collect();
        assert_eq!(row, [0.0, 0.0, 40.0, 40.0, 40.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn every_bundled_wallpaper_opens() {
        for def in &crate::registry::Registry::with_builtins().wallpapers {
            assert!(read(&def.source).is_ok_and(|p| p.width() > 0), "{} must open", def.name);
        }
    }

    #[test]
    fn a_file_that_is_no_picture_says_so() {
        assert!(open_picture(Path::new("Cargo.toml")).is_err());
        assert!(open_picture(Path::new("no-such-file.png")).is_err());
    }
}
