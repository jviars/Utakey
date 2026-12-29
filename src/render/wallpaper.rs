//! Wallpapers are generated in plain Rust, once per selection, into a texture.
//! No shaders anywhere: the same code runs identically on Metal and GL,
//! and a still picture never needs repainting.

use macroquad::prelude::*;
use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;

use crate::registry::ProcKind;

// ---------- noise ----------

fn hash2(x: i32, y: i32, seed: u64) -> f32 {
    let mut h = DefaultHasher::new();
    h.write_u64(seed);
    h.write_i32(x);
    h.write_i32(y);
    let v = h.finish();
    // scramble to 0..1
    let s = (v % 100000) as f32 / 100000.0;
    s
}

/// smootherstep-interpolated value noise, 0..1
fn noise2(x: f32, y: f32, seed: u64) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = x - x.floor();
    let yf = y - y.floor();
    let s = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let u = s(xf);
    let v = s(yf);
    let a = hash2(xi, yi, seed);
    let b = hash2(xi + 1, yi, seed);
    let c = hash2(xi, yi + 1, seed);
    let d = hash2(xi + 1, yi + 1, seed);
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}

fn fbm(x: f32, y: f32, octaves: usize, seed: u64) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for o in 0..octaves {
        sum += amp * noise2(x * freq, y * freq, seed + o as u64 * 131);
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    sum / norm
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

type Rgb = [f32; 3];

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn hex(v: u32) -> Rgb {
    [((v >> 16) & 0xFF) as f32 / 255.0, ((v >> 8) & 0xFF) as f32 / 255.0, (v & 0xFF) as f32 / 255.0]
}

/// A wallpaper generator: given pixel position in 0..1, return rgb 0..1.
/// `w`/`h` give the texture size so effects can be aspect-aware.
fn paint(kind: ProcKind, u: f32, v: f32, aspect: f32) -> Rgb {
    match kind {
        ProcKind::Moss => moss(u, v, aspect),
        ProcKind::Dunes => dunes(u, v, aspect),
        ProcKind::StillWater => still_water(u, v, aspect),
        ProcKind::Afternoon => afternoon(u, v, aspect),
        ProcKind::Pines => pines(u, v, aspect),
        ProcKind::MarbledInk => marbled_ink(u, v, aspect),
        ProcKind::Plain => plain(u, v, aspect),
        ProcKind::MistyHills => misty_hills(u, v, aspect),
    }
}

/// Deep green, calm and dark. A faint glow low in the frame, vignette, grain.
fn moss(u: f32, v: f32, _aspect: f32) -> Rgb {
    let top = hex(0x0b241c);
    let bottom = hex(0x16402e);
    let mut c = mix(top, bottom, v.powf(1.3));
    // a quiet warmth low in the frame
    let dx = (u - 0.5) * 1.6;
    let dy = (v - 0.92) * 1.4;
    let glow = (-(dx * dx + dy * dy) * 2.2).exp() * 0.16;
    c = mix(c, hex(0x2a5c3e), glow);
    // gentle large-scale variation so the green never feels flat
    let n = fbm(u * 3.0, v * 3.0, 3, 7);
    c = mix(c, hex(0x0d2c22), (n - 0.5) * 0.5);
    c
}

/// Warm dunes rolling to the horizon, light from the upper right.
fn dunes(u: f32, v: f32, aspect: f32) -> Rgb {
    let x = u * aspect;
    // sky-less: the frame is all sand, bands of dunes receding
    let horizon = 0.30;
    if v < horizon {
        // warm haze above the furthest dune
        let t = v / horizon;
        return mix(hex(0x7a4c33), hex(0xc88a5a), t.powf(1.4));
    }
    // four ridges; each fills below its curve
    let ridges = [
        (0.34, 0.045, 2.2, hex(0xc68a58), hex(0xa06a42), 0.9),
        (0.46, 0.06, 1.7, hex(0xb2794b), hex(0x8a5736), 1.7),
        (0.62, 0.075, 1.3, hex(0x96552f), hex(0x74401f), 2.9),
        (0.82, 0.09, 1.0, hex(0x7c4526), hex(0x5c3018), 4.1),
    ];
    let mut c = mix(hex(0xc88a5a), hex(0xb2794b), 0.4);
    for &(base, amp, freq, lit, shadow, seedf) in &ridges {
        let seed = (seedf * 100.0) as u64;
        let ridge = base + amp * (fbm(x * freq + seedf, seedf * 3.1, 3, seed) - 0.5) * 2.0
            + 0.028 * (x * freq * 2.0 + seedf).sin();
        if v >= ridge {
            let depth = ((v - ridge) / (1.0 - ridge + 0.001)).min(1.0);
            // lit near the crest, shadowed in the valleys
            let crest = (-(v - ridge) * 18.0).exp();
            c = mix(shadow, lit, crest * 0.9 + 0.1);
            c = mix(c, shadow, depth * 0.5);
        }
    }
    // soft light from upper right
    let light = (u * 0.9 + (1.0 - v) * 0.4 - 0.4).max(0.0) * 0.22;
    c = mix(c, hex(0xe8b880), light * light);
    c
}

/// Dark water at rest: horizontal ripples catching a dim light.
fn still_water(u: f32, v: f32, aspect: f32) -> Rgb {
    let x = u * aspect;
    let deep = hex(0x101c28);
    let far = hex(0x33506a);
    let mut c = mix(far, deep, (v * 1.2).powf(1.3).min(1.0));
    // long thin ripples: noise stretched hard along x
    let band = fbm(x * 42.0, v * 300.0, 3, 21);
    let ripple = (band - 0.5) * 0.30 * (0.3 + v * 1.1);
    c = mix(c, hex(0x4a6a8a), clamp01(ripple));
    c = mix(c, hex(0x0a141e), clamp01(-ripple * 1.1));
    // a second, finer ripple layer so the surface reads as water not banding
    let fine = fbm(x * 120.0, v * 520.0, 2, 27);
    c = mix(c, hex(0x54748f), clamp01((fine - 0.5) * 0.12 * (0.4 + v)));
    // the lane of reflected light, broken by the ripples
    let lane = (-((u - 0.42) * 5.5).powi(2)).exp() * 0.55;
    let shimmer = fbm(x * 70.0, v * 340.0, 2, 33);
    c = mix(c, hex(0x89a8c4), clamp01(lane * shimmer * (1.15 - v) * 0.9));
    c
}

/// Late sun through a window across a warm dark room.
fn afternoon(u: f32, v: f32, aspect: f32) -> Rgb {
    let x = u * aspect;
    let mut c = mix(hex(0x2c1c12), hex(0x4a2e1a), (1.0 - v) * 0.55 + u * 0.2);
    // two broad diagonal shafts of light
    for &(cx, wdt, strength) in &[(0.62f32, 0.16f32, 0.5f32), (0.94, 0.10, 0.32)] {
        // the shaft slants down-left as it descends
        let axis = cx - v * 0.34;
        let d = ((x - axis) / wdt).abs();
        let shaft = (1.0 - d).max(0.0);
        let soft = shaft * shaft * (3.0 - 2.0 * shaft);
        let feather = fbm(x * 6.0, v * 6.0, 2, (cx * 977.0) as u64) * 0.35 + 0.65;
        c = mix(c, hex(0xc98d4e), soft * strength * feather * (0.35 + 0.65 * v));
    }
    // floor glow where the light lands
    let pool = (-((u - 0.45) * 2.6).powi(2) - ((v - 0.97) * 4.5).powi(2)).exp() * 0.5;
    c = mix(c, hex(0x8a5a2e), pool);
    c
}

/// spruce silhouette height above `base` along one row of trees —
/// each cell holds one tree, triangular with a slightly rounded profile
fn spruce_edge(x: f32, base: f32, cell_w: f32, height: f32, seed: u64) -> f32 {
    let cell = (x / cell_w).floor();
    let f = (x / cell_w) - cell;
    // trees wander across their cells, so the row never becomes a fence
    let lean = (noise2(cell, 3.0, seed) - 0.5) * 0.8;
    // height varies wildly, and some cells hold only a sapling or a gap
    let roll = noise2(cell, 7.0, seed);
    let h = if roll < 0.18 {
        height * 0.22 // a gap or a sapling — the rows behind show through
    } else {
        height * (0.45 + 0.75 * roll)
    };
    // width varies with height: tall trees spread wider
    let halfw = 0.28 + 0.30 * noise2(cell, 11.0, seed);
    let d = ((f - 0.5 - lean * 0.5).abs() / halfw).min(1.0);
    let peak = (1.0 - d).powf(0.75);
    base - peak * h
}

/// A forest in fog: row upon row of spruces, each nearer row darker,
/// the furthest almost breath. The near trees are close to black.
fn pines(u: f32, v: f32, aspect: f32) -> Rgb {
    let x = u * aspect;
    // fog brightens toward the treeline and dims again at the very top
    let mut c = mix(hex(0x61746a), hex(0xbcc8bd), v.powf(0.9));
    c = mix(hex(0x5f7367), c, clamp01(v * 2.2 + 0.25));

    // far to near: (baseline, tree height, cell width)
    let rows = [
        (0.56f32, 0.075f32, 0.030f32),
        (0.68, 0.110, 0.055),
        (0.82, 0.150, 0.090),
        (0.99, 0.200, 0.150),
    ];
    for (i, &(base, th, cw)) in rows.iter().enumerate() {
        let depth = i as f32 / (rows.len() - 1) as f32;
        let seed = 900u64 + i as u64 * 61;
        // the forest floor rolls gently beneath the trees
        let ground = base + (fbm(x * 1.6 + i as f32 * 9.0, i as f32 * 4.0, 3, seed) - 0.5) * 0.05;
        let edge = spruce_edge(x, ground, cw, th, seed).min(ground);
        if v > edge {
            // colour deepens with nearness: pale sage far away, near-black green close
            let tree = mix(hex(0x8ea396), hex(0x101f18), depth.powf(1.35));
            // fog pooling against the top edge of each row
            let mist = clamp01(1.0 - (v - edge) * 14.0) * (1.0 - depth * 0.7) * 0.6;
            c = mix(tree, hex(0xa8b8ac), mist);
        }
    }
    c
}
fn marbled_ink(u: f32, v: f32, aspect: f32) -> Rgb {
    let x = u * aspect;
    // domain warping: bend the coordinate field twice
    let wx = fbm(x * 2.0, v * 2.0, 4, 401);
    let wy = fbm(x * 2.0 + 40.0, v * 2.0 + 40.0, 4, 402);
    let wxx = x + 1.4 * (wx - 0.5);
    let wyy = v + 1.4 * (wy - 0.5);
    let w2x = fbm(wxx * 2.4 + 9.0, wyy * 2.4, 4, 403);
    let w2y = fbm(wxx * 2.4, wyy * 2.4 + 9.0, 4, 404);
    let fx = wxx + 0.9 * (w2x - 0.5);
    let fy = wyy + 0.9 * (w2y - 0.5);

    let field = fbm(fx * 3.1, fy * 3.1, 5, 405);
    // veins: thin bright lines where the warped field crosses certain levels
    let vein1 = 1.0 - ((field - 0.52).abs() * 34.0).min(1.0);
    let vein2 = 1.0 - ((field - 0.62).abs() * 26.0).min(1.0);

    let deep = hex(0x131a33);
    let mid = hex(0x232f52);
    let mut c = mix(deep, mid, field);
    c = mix(c, hex(0x51628c), vein1 * 0.5);
    c = mix(c, hex(0x3a4a74), vein2 * 0.35);
    // faint warm glint in the deepest swirls
    let glint = (1.0 - ((field - 0.44).abs() * 30.0).min(1.0)) * 0.16;
    c = mix(c, hex(0x8a6f4d), glint * glint);
    c
}

/// Almost nothing at all: a breath of green-black, darker at the edges.
/// For when the music wants no company.
fn plain(u: f32, v: f32, _aspect: f32) -> Rgb {
    let mut c = mix(hex(0x101814), hex(0x182019), v.powf(1.3));
    let lift = (-((u - 0.5) * (u - 0.5) + (v - 0.42) * (v - 0.42)) * 2.2).exp() * 0.16;
    c = mix(c, hex(0x232e26), lift);
    c
}

/// Hills layered in mist: ridge after ridge receding, each paler than the
/// one in front of it, the furthest almost dissolved into the sky.
fn misty_hills(u: f32, v: f32, aspect: f32) -> Rgb {
    let x = u * aspect;
    // the sky is quietest at the top and thickens toward the first ridge
    let mut c = mix(hex(0x869c90), hex(0x9fb2a6), v.powf(0.8));
    // far to near, so nearer ridges paint over further ones. the last ridge
    // is low and wide enough that the foreground is always covered
    let layers = [
        (0.36f32, 0.045f32),
        (0.48, 0.055),
        (0.61, 0.065),
        (0.74, 0.075),
        (0.90, 0.085),
    ];
    for (layer, &(base, amp)) in layers.iter().enumerate() {
        let f = layer as f32 / (layers.len() - 1) as f32;
        let seed = 500u64 + layer as u64 * 77;
        let shape = fbm(x * (1.15 + f * 0.3) + f * 11.7, f * 3.3, 4, seed) - 0.5;
        let ridge = base - shape * 2.0 * amp;
        if v > ridge {
            let hill = mix(hex(0x7e948a), hex(0x15241d), f.powf(1.3));
            // mist collects in a band just under each ridge line
            let band = clamp01(1.0 - (v - ridge) * 8.0) * 0.5 * (1.0 - f * 0.55);
            c = mix(hill, hex(0x90a499), band);
        }
    }
    c
}

/// shared finishing: vignette + fine grain, which every wallpaper wears
fn finish(c: Rgb, u: f32, v: f32, seed: u64) -> Rgb {
    let dx = u - 0.5;
    let dy = v - 0.5;
    let vign = 1.0 - (dx * dx + dy * dy) * 0.9;
    let mut out = [c[0] * vign, c[1] * vign, c[2] * vign];
    let grain = (hash2((u * 2048.0) as i32, (v * 2048.0) as i32, seed) - 0.5) * 0.028;
    out[0] = clamp01(out[0] + grain);
    out[1] = clamp01(out[1] + grain);
    out[2] = clamp01(out[2] + grain);
    out
}

// ---------- generation & caching ----------

pub const WP_W: u32 = 960;
pub const WP_H: u32 = 600;
pub const WP_ASPECT: f32 = 960.0 / 600.0;

/// Generate the wallpaper pixels. `blur` 0..1 softens through downscaling,
/// then a small true blur; heavy blur is mostly just a small image stretched big.
pub fn generate(kind: ProcKind, blur: f32) -> Image {
    let shrink = 1.0 + blur * 7.0;
    let w = ((WP_W as f32 / shrink).max(64.0) as u32).min(u16::MAX as u32);
    let h = ((WP_H as f32 / shrink).max(40.0) as u32).min(u16::MAX as u32);

    let mut img = Image::gen_image_color(w as u16, h as u16, Color::new(0.0, 0.0, 0.0, 1.0));
    let seed = 1000 + kind as u64 * 77;
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let v = (y as f32 + 0.5) / h as f32;
            let c = paint(kind, u, v, WP_ASPECT);
            let c = finish(c, u, v, seed);
            img.set_pixel(x, y, Color::new(c[0], c[1], c[2], 1.0));
        }
    }

    if blur > 0.02 {
        let radius = (1.0 + blur * 4.0) as usize;
        box_blur(&mut img, radius);
        box_blur(&mut img, radius);
    }
    img
}

/// Two-pass box blur with sliding windows; two passes read as a soft gaussian.
fn box_blur(img: &mut Image, radius: usize) {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if radius == 0 || w == 0 || h == 0 {
        return;
    }
    let px: Vec<[f32; 3]> = img
        .bytes
        .chunks(4)
        .map(|b| [b[0] as f32 / 255.0, b[1] as f32 / 255.0, b[2] as f32 / 255.0])
        .collect();

    // horizontal pass
    let mut tmp = vec![[0f32; 3]; w * h];
    for y in 0..h {
        let row = y * w;
        let mut acc = [0f32; 3];
        let mut count = 0usize;
        for x in 0..=radius.min(w - 1) {
            let c = px[row + x];
            acc[0] += c[0];
            acc[1] += c[1];
            acc[2] += c[2];
            count += 1;
        }
        for x in 0..w {
            tmp[row + x] = [acc[0] / count as f32, acc[1] / count as f32, acc[2] / count as f32];
            // slide from x to x+1: drop what falls off the left, take what enters at the right
            let out_idx = x as isize - radius as isize;
            if out_idx >= 0 {
                let c = px[row + out_idx as usize];
                acc[0] -= c[0];
                acc[1] -= c[1];
                acc[2] -= c[2];
                count -= 1;
            }
            let in_idx = x + radius + 1;
            if in_idx <= w - 1 {
                let c = px[row + in_idx];
                acc[0] += c[0];
                acc[1] += c[1];
                acc[2] += c[2];
                count += 1;
            }
        }
    }

    // vertical pass
    for x in 0..w {
        let mut acc = [0f32; 3];
        let mut count = 0usize;
        for y in 0..=radius.min(h - 1) {
            let c = tmp[y * w + x];
            acc[0] += c[0];
            acc[1] += c[1];
            acc[2] += c[2];
            count += 1;
        }
        for y in 0..h {
            img.set_pixel(
                x as u32,
                y as u32,
                Color::new(acc[0] / count as f32, acc[1] / count as f32, acc[2] / count as f32, 1.0),
            );
            let out_idx = y as isize - radius as isize;
            if out_idx >= 0 {
                let c = tmp[out_idx as usize * w + x];
                acc[0] -= c[0];
                acc[1] -= c[1];
                acc[2] -= c[2];
                count -= 1;
            }
            let in_idx = y + radius + 1;
            if in_idx <= h - 1 {
                let c = tmp[in_idx * w + x];
                acc[0] += c[0];
                acc[1] += c[1];
                acc[2] += c[2];
                count += 1;
            }
        }
    }
}

/// A wallpaper at a chosen pixel size — used for the settings thumbnails.
pub fn generate_sized(kind: ProcKind, blur: f32, w: u16, h: u16) -> Image {
    let mut img = Image::gen_image_color(w, h, Color::new(0.0, 0.0, 0.0, 1.0));
    let seed = 1000 + kind as u64 * 77;
    let aspect = w as f32 / h as f32;
    for y in 0..h as u32 {
        for x in 0..w as u32 {
            let u = (x as f32 + 0.5) / w as f32;
            let v = (y as f32 + 0.5) / h as f32;
            let c = paint(kind, u, v, aspect);
            let c = finish(c, u, v, seed);
            img.set_pixel(x, y, Color::new(c[0], c[1], c[2], 1.0));
        }
    }
    if blur > 0.02 {
        box_blur(&mut img, 1);
    }
    round_corners(&mut img, (w as f32 * 0.06).max(3.0));
    img
}

/// fade the corners of an image to transparent along a rounded path
pub fn round_thumb_corners(img: &mut Image, radius: f32) {
    round_corners(img, radius)
}

fn round_corners(img: &mut Image, radius: f32) {
    let w = img.width as f32;
    let h = img.height as f32;
    for y in 0..img.height as u32 {
        for x in 0..img.width as u32 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            // distance into the corner squares; positive means inside the round
            let cx = if px < radius {
                radius
            } else if px > w - radius {
                w - radius
            } else {
                px
            };
            let cy = if py < radius {
                radius
            } else if py > h - radius {
                h - radius
            } else {
                py
            };
            let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            if d > radius {
                let fade = ((radius + 0.75 - d) / 1.5).clamp(0.0, 1.0);
                let mut c = img.get_pixel(x, y);
                c.a *= fade;
                img.set_pixel(x, y, c);
            }
        }
    }
}
