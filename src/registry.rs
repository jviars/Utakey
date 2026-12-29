//! The content registry. Everything the player can wear — wallpapers, colour
//! pairs — lives here, whether it shipped with the app or came from an
//! extension. Built-ins are registered exactly like extension content is,
//! so extensions are first-class from the start.

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum ProcKind {
    Moss,
    MistyHills,
    Pines,
    StillWater,
    Dunes,
    Afternoon,
    MarbledInk,
    Plain,
}

impl ProcKind {
    pub const ALL: [ProcKind; 8] = [
        ProcKind::Moss,
        ProcKind::MistyHills,
        ProcKind::Pines,
        ProcKind::StillWater,
        ProcKind::Dunes,
        ProcKind::Afternoon,
        ProcKind::MarbledInk,
        ProcKind::Plain,
    ];
}

#[derive(Clone)]
pub enum WallpaperSource {
    /// generated in code, resolution independent
    Procedural(ProcKind),
    /// an image file — from an extension, or a picture the user picked
    ImageFile(PathBuf),
}

#[derive(Clone)]
pub struct WallpaperDef {
    pub id: String,
    pub name: String,
    pub source: WallpaperSource,
    /// where this came from: "builtin", an extension id, or "user"
    pub origin: String,
}

#[derive(Clone, Copy, PartialEq)]
pub struct ColorPair {
    /// left hand, right hand — rgb 0-1
    pub left: [f32; 3],
    pub right: [f32; 3],
}

#[derive(Clone)]
pub struct ColorPairDef {
    pub id: String,
    pub name: String,
    pub pair: ColorPair,
    pub origin: String,
}

pub struct Registry {
    pub wallpapers: Vec<WallpaperDef>,
    pub color_pairs: Vec<ColorPairDef>,
}

pub fn hex_color(s: &str) -> Option<[f32; 3]> {
    let s = s.trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([
        ((v >> 16) & 0xFF) as f32 / 255.0,
        ((v >> 8) & 0xFF) as f32 / 255.0,
        (v & 0xFF) as f32 / 255.0,
    ])
}

pub fn color_to_hex(c: [f32; 3]) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (c[0] * 255.0).round() as u8,
        (c[1] * 255.0).round() as u8,
        (c[2] * 255.0).round() as u8
    )
}

impl Registry {
    pub fn with_builtins() -> Self {
        let mut r = Registry { wallpapers: Vec::new(), color_pairs: Vec::new() };

        let names = [
            (ProcKind::Moss, "moss", "Moss"),
            (ProcKind::MistyHills, "misty-hills", "Misty hills"),
            (ProcKind::Pines, "pines", "Pines"),
            (ProcKind::StillWater, "still-water", "Still water"),
            (ProcKind::Dunes, "dunes", "Dunes"),
            (ProcKind::Afternoon, "afternoon", "Afternoon"),
            (ProcKind::MarbledInk, "marbled-ink", "Marbled ink"),
            (ProcKind::Plain, "plain", "Plain"),
        ];
        for (kind, slug, name) in names {
            r.wallpapers.push(WallpaperDef {
                id: format!("builtin.{slug}"),
                name: name.to_string(),
                source: WallpaperSource::Procedural(kind),
                origin: "builtin".into(),
            });
        }

        let pairs = [
            ("coral-gold", "Coral & gold", "#ef7a63", "#e6bc55"),
            ("teal-cream", "Teal & cream", "#5fbdb2", "#ece2c8"),
            ("rose-peach", "Rose & peach", "#e58aa5", "#f2b98a"),
            ("sky-lilac", "Sky & lilac", "#7fb2e0", "#c9a8e0"),
            ("leaf-ivory", "Leaf & ivory", "#9fbf7f", "#f0ead8"),
        ];
        for (slug, name, left, right) in pairs {
            r.color_pairs.push(ColorPairDef {
                id: format!("builtin.{slug}"),
                name: name.into(),
                pair: ColorPair {
                    left: hex_color(left).unwrap(),
                    right: hex_color(right).unwrap(),
                },
                origin: "builtin".into(),
            });
        }
        r
    }

    pub fn wallpaper(&self, id: &str) -> Option<&WallpaperDef> {
        self.wallpapers.iter().find(|w| w.id == id)
    }

    pub fn color_pair(&self, id: &str) -> Option<&ColorPairDef> {
        self.color_pairs.iter().find(|c| c.id == id)
    }

    pub fn add_wallpaper(&mut self, def: WallpaperDef) {
        // a later registration with the same id replaces the earlier one
        self.wallpapers.retain(|w| w.id != def.id);
        self.wallpapers.push(def);
    }

    pub fn add_color_pair(&mut self, def: ColorPairDef) {
        self.color_pairs.retain(|c| c.id != def.id);
        self.color_pairs.push(def);
    }
}
