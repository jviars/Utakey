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
        ProcKind::Ambient => ambient(u, v, aspect),
        ProcKind::Dunes => dunes(u, v, aspect),
        ProcKind::StillWater => still_water(u, v, aspect),
        ProcKind::Afternoon => afternoon(u, v, aspect),
        ProcKind::Pines => pines(u, v, aspect),
        ProcKind::MarbledInk => marbled_ink(u, v, aspect),
        ProcKind::Slate => slate(u, v, aspect),
        ProcKind::Ember => ember(u, v, aspect),
    }
}

/// Deep green, calm and dark. A faint glow low in the frame, vignette, grain.
fn ambient(u: f32, v: f32, _aspect: f32) -> Rgb {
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

/// A pine forest in fog, ridge upon ridge fading away.
fn pines(u: f32, v: f32, aspect: f32) -> Rgb {
    let x = u * aspect;
    let fog = hex(0xb9c4bb);
    let mut c = mix(hex(0x9fafa6), hex(0x7e938a), v);
    // distant mist brightening in the middle band
    c = mix(c, fog, (-(v - 0.42).powi(2) * 6.0).exp() * 0.5);

    // five rows of trees, far to near
    let rows = [
        (0.44, 0.030, hex(0x8fa39a), 0.55, 31u64),
        (0.54, 0.042, hex(0x748e83), 0.75, 77),
        (0.66, 0.055, hex(0x57746a), 1.0, 131),
        (0.80, 0.070, hex(0x3c574d), 1.35, 197),
        (0.98, 0.092, hex(0x27423a), 1.8, 251),
    ];
    for &(base, size, color, scale, seed) in &rows {
        // a row is a picket of little triangles over a filled treeline
        let tree_line = base - size * 1.6 * fbm(x * 3.0 * scale + seed as f32, seed as f32, 2, seed);
        if v >= tree_line {
            // inside the forest band: individual trees as repeating spires
            let spacing = size * 0.55;
            let cell = (x / spacing).floor();
            let cx = (cell + 0.5) * spacing + (noise2(cell as f32, 0.0, seed) - 0.5) * spacing * 0.6;
            let th = size * (0.8 + 0.5 * noise2(cell as f32, 1.0, seed));
            let halfw = th * 0.34;
            // tree spire apex sits above the treeline baseline
            let top = tree_line - th * (1.1 + 0.5 * noise2(cell as f32, 2.0, seed));
            let foot = tree_line + th * 0.25;
            let mut in_tree = false;
            if v >= top && v <= foot {
                let t = (v - top) / (foot - top);
                // a pine silhouette: narrow at tip, widening in steps
                let widen = t.powf(0.8) * (1.0 + 0.25 * (t * 9.0).sin().max(0.0));
                if (x - cx).abs() < halfw * widen {
                    in_tree = true;
                }
            }
            if in_tree || v >= tree_line + th * 0.22 {
                // depth haze: rows further up (farther) blend into the fog
                let haze = (1.0 - v).clamp(0.0, 1.0) * 0.55;
                let mut tc = mix(color, fog, haze * haze);
                if v >= tree_line + th * 0.22 && !in_tree {
                    // the solid undergrowth mass, slightly darker
                    tc = mix(color, hex(0x1e332c), 0.35);
                    tc = mix(tc, fog, haze * haze * 0.8);
                }
                c = tc;
            }
        }
    }
    c
}

/// Ink marbled in deep water: indigo swirls with pale veins.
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

/// Quiet cool grey, a soft horizon band of light.
fn slate(u: f32, v: f32, aspect: f32) -> Rgb {
    let x = u * aspect;
    // layered stone: broad tonal drift, a pale vein wandering diagonally,
    // and a fine grain over everything
    let mut c = mix(hex(0x232b34), hex(0x39434e), v.powf(1.1));
    let drift = fbm(x * 1.8, v * 1.8, 4, 601);
    c = mix(c, hex(0x1a2129), clamp01((drift - 0.5) * 0.9));
    c = mix(c, hex(0x495462), clamp01((drift - 0.55) * 0.5));
    // veins: ridged noise pulled along a diagonal
    let d = (x * 0.9 + v * 1.6) * 2.2;
    let vein = (fbm(d, v * 3.0, 4, 877) - 0.5).abs();
    let vein_l = clamp01(1.0 - vein * 9.0) * 0.30;
    c = mix(c, hex(0x5c6875), vein_l);
    let vein2 = (fbm(d * 0.6 + 4.0, v * 2.0 + 9.0, 4, 913) - 0.5).abs();
    c = mix(c, hex(0x10161c), clamp01(1.0 - vein2 * 11.0) * 0.35);
    // fine grain
    let g = fbm(x * 34.0, v * 34.0, 2, 77);
    c = mix(c, hex(0x2e3740), clamp01((g - 0.5) * 0.35));
    // cool light settling from the top-left
    let light = (-((u * 1.1 + v * 0.9) - 0.35).powi(2) * 2.6).exp() * 0.22;
    c = mix(c, hex(0x55606c), light);
    c
}

/// Near-dark warmth, embers glowing low in the frame.
fn ember(u: f32, v: f32, aspect: f32) -> Rgb {
    let x = u * aspect;
    let _ = x;
    let mut c = mix(hex(0x120b08), hex(0x241209), v.powf(1.5));
    let dx = (u - 0.5) * 1.9;
    let dy = (v - 1.02) * 1.7;
    let glow = (-(dx * dx + dy * dy) * 2.6).exp();
    c = mix(c, hex(0x74331a), glow * 0.65);
    c = mix(c, hex(0xb36a2c), glow * glow * 0.5);
    // sparse brighter flecks in the glow
    let n = noise2((u * 160.0) as i32 as f32, (v * 160.0) as i32 as f32, 707);
    let fleck = if n > 0.996 { (n - 0.996) * 250.0 * glow } else { 0.0 };
    c = mix(c, hex(0xe8a34e), clamp01(fleck));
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
