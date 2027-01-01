//! The content registry. Everything the player can wear — wallpapers, colour
//! pairs — lives here, whether it shipped with the app or came from an
//! extension. Built-ins are registered exactly like extension content is,
//! so extensions are first-class from the start.

use std::path::PathBuf;
use std::rc::Rc;

use macroquad::prelude::Color;

use crate::i18n::say;
use crate::library::id_of;
use crate::render::gfx::rgb;
use crate::render::palette::{on_white, Palette, LIME};
use crate::render::theme::Theme;
use crate::studio::patterns::Pattern;

#[derive(Clone)]
pub enum WallpaperSource {
    /// white, like the page around it
    Paper,
    /// two gradients made in code
    Moss,
    Plain,
    /// a picture bundled with the app
    Painting(&'static [u8]),
    /// an image file — from an extension, or a picture of your own
    Picture(PathBuf),
}

impl WallpaperSource {
    /// gradients stretch to any shape without harm, pictures don't
    pub fn is_gradient(&self) -> bool {
        matches!(self, WallpaperSource::Paper | WallpaperSource::Moss | WallpaperSource::Plain)
    }
}

#[derive(Clone)]
pub struct WallpaperDef {
    pub id: String,
    pub name: String,
    pub source: WallpaperSource,
    /// where this came from: "builtin", an extension id, or "user"
    pub origin: String,
    /// the colours that read well on it
    pub palette: Palette,
    /// the darkness it starts with, 0..1
    pub dark: f32,
}

impl WallpaperDef {
    /// a picture the app knows nothing about: neutral colours, well darkened
    pub fn picture(id: String, name: String, path: PathBuf, origin: String) -> Self {
        WallpaperDef { id, name, source: WallpaperSource::Picture(path), origin, palette: Palette::new(0x15181A, 0xFF9C7D, 0xFFDD8F), dark: 0.45 }
    }

    /// what it is called where you choose it. Extension names are theirs;
    /// your own picture has a stable English name and a translated label.
    pub fn display_name(&self) -> &str {
        if self.id == YOUR_PICTURE { say("Your picture") } else { builtin_name(&self.origin, &self.name) }
    }
}

/// where the colours of the two hands come from
#[derive(Clone, Copy, PartialEq)]
pub enum HandColours {
    /// the two that come with the wallpaper
    FromWallpaper,
    /// black on a light wallpaper and white on a dark one, the left hand hollow
    OneColour,
    Pair(ColorPair),
}

impl HandColours {
    /// a wallpaper's palette with these for the hands
    pub fn on(self, palette: Palette) -> Palette {
        match self {
            HandColours::FromWallpaper => palette,
            HandColours::OneColour => Palette { left: palette.line(), right: palette.line(), ..palette },
            HandColours::Pair(p) if palette.is_light() => Palette { left: on_white(p.left), right: on_white(p.right), ..palette },
            HandColours::Pair(p) => Palette { left: p.left, right: p.right, ..palette },
        }
    }
}

/// left hand, right hand
#[derive(Clone, Copy, PartialEq)]
pub struct ColorPair {
    pub left: Color,
    pub right: Color,
}

#[derive(Clone)]
pub struct ColorPairDef {
    pub id: String,
    pub name: String,
    pub colours: HandColours,
    pub origin: String,
}

/// what the piano sounds like
#[derive(Clone)]
pub enum SoundSource {
    /// the SoundFont that comes with the app
    Bundled,
    /// one from an extension, or of your own
    File(PathBuf),
}

#[derive(Clone)]
pub struct SoundDef {
    pub id: String,
    pub name: String,
    pub source: SoundSource,
    pub origin: String,
}

/// what the page and its controls are made of
#[derive(Clone)]
pub struct ThemeDef {
    pub id: String,
    pub name: String,
    pub theme: Theme,
    pub origin: String,
}

#[derive(Clone)]
pub enum PieceSource {
    Bundled(&'static [u8]),
    File(PathBuf),
}

/// a piece you could add to your own
#[derive(Clone)]
pub struct PieceOffer {
    /// the id it has in the library once it is there
    pub id: String,
    pub title: String,
    pub composer: String,
    pub source: PieceSource,
    pub origin: String,
}

impl PieceOffer {
    pub fn new(title: &str, composer: &str, source: PieceSource, origin: &str) -> Result<Self, String> {
        let mut offer = PieceOffer { id: String::new(), title: title.into(), composer: composer.into(), source, origin: origin.into() };
        offer.id = id_of(&offer.read()?);
        Ok(offer)
    }

    pub fn read(&self) -> Result<Vec<u8>, String> {
        match &self.source {
            PieceSource::Bundled(bytes) => Ok(bytes.to_vec()),
            PieceSource::File(path) => std::fs::read(path).map_err(|_| crate::say!("the file of “{title}” couldn't be read", title = self.title)),
        }
    }
}

/// the sound everything falls back to
pub const OWN_SOUND: &str = "builtin.piano";
/// the wallpaper and colours everything falls back to
pub const PAPER: &str = "builtin.paper";
pub const MATCH_WALLPAPER: &str = "builtin.match";
pub const LIGHT: &str = "builtin.light";
pub const DARK: &str = "builtin.dark";
/// whichever of those two the computer itself wears
pub const LIKE_SYSTEM: &str = "builtin.system";
/// the id of the one you put together yourself
pub const YOUR_THEME: &str = "user.theme";
/// the id "Your picture" always has
pub const YOUR_PICTURE: &str = "user.picture";

pub struct Registry {
    pub themes: Vec<ThemeDef>,
    pub wallpapers: Vec<WallpaperDef>,
    pub color_pairs: Vec<ColorPairDef>,
    pub sounds: Vec<SoundDef>,
    pub pieces: Vec<PieceOffer>,
    pub patterns: Vec<Rc<Pattern>>,
}

impl ColorPairDef {
    /// what it is called where you choose it. Extension names are theirs.
    pub fn display_name(&self) -> &str {
        builtin_name(&self.origin, &self.name)
    }
}

impl SoundDef {
    /// what it is called where you choose it. Extension and file names are theirs.
    pub fn display_name(&self) -> &str {
        builtin_name(&self.origin, &self.name)
    }
}

impl ThemeDef {
    /// what it is called where you choose it. Extension names are theirs.
    pub fn display_name(&self) -> &str {
        builtin_name(&self.origin, &self.name)
    }
}

impl PieceOffer {
    /// a starter's title where it is offered. Extension pieces keep their own names.
    pub fn display_title(&self) -> &str {
        if self.origin == "builtin" { piece_name(&self.title) } else { &self.title }
    }

    /// a starter's attribution where it is offered. Extension pieces keep their own.
    pub fn display_composer(&self) -> &str {
        if self.origin == "builtin" { piece_name(&self.composer) } else { &self.composer }
    }
}

/// The English name is the machine-facing and API-facing one. Only the few
/// names that ship with the app have translations; everything else is already
/// somebody's own name for their content.
fn builtin_name<'a>(origin: &str, name: &'a str) -> &'a str {
    if origin != "builtin" {
        return name;
    }
    shipped_name(name)
}

/// one of the names that ship with the app, translated for reading. Content
/// that comes from elsewhere, or a name somebody wrote, passes through as it is.
pub(crate) fn shipped_name(name: &str) -> &str {
    match name {
        "Built-in piano" => say("Built-in piano"),
        "Light" => say("Light"),
        "Dark" => say("Dark"),
        "Paper" => say("Paper"),
        "Moss" => say("Moss"),
        "Misty hills" => say("Misty hills"),
        "Pines" => say("Pines"),
        "Still water" => say("Still water"),
        "Dunes" => say("Dunes"),
        "Afternoon" => say("Afternoon"),
        "Marbled ink" => say("Marbled ink"),
        "Plain" => say("Plain"),
        "Match the wallpaper" => say("Match the wallpaper"),
        "Black and white" => say("Black and white"),
        "Coral and gold" => say("Coral and gold"),
        "Mint and cream" => say("Mint and cream"),
        "Rose and butter" => say("Rose and butter"),
        "Lilac and lime" => say("Lilac and lime"),
        other => other,
    }
}

/// a piece title or attribution that ships with the app, or the attribution
/// given to music of your own until you name it otherwise
pub(crate) fn piece_name(name: &str) -> &str {
    match name {
        "Canon in D" => say("Canon in D"),
        "Johann Pachelbel" => say("Johann Pachelbel"),
        "Your music" => say("Your music"),
        "Exercise" => say("Exercise"),
        "Twinkle, Twinkle, Little Star" => say("Twinkle, Twinkle, Little Star"),
        "Ode to Joy" => say("Ode to Joy"),
        "Minuet in G" => say("Minuet in G"),
        "Für Elise" => say("Für Elise"),
        "French folk song, easy" => say("French folk song, easy"),
        "Ludwig van Beethoven, easy" => say("Ludwig van Beethoven, easy"),
        "Christian Petzold, first part" => say("Christian Petzold, first part"),
        "Ludwig van Beethoven, the beginning" => say("Ludwig van Beethoven, the beginning"),
        other => other,
    }
}

pub fn hex_color(s: &str) -> Option<Color> {
    let s = s.trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    u32::from_str_radix(s, 16).ok().map(rgb)
}

impl Registry {
    pub fn with_builtins() -> Self {
        let sound = SoundDef { id: OWN_SOUND.into(), name: "Built-in piano".into(), source: SoundSource::Bundled, origin: "builtin".into() };
        let theme = |id: &str, name: &str, theme| ThemeDef { id: id.into(), name: name.into(), theme, origin: "builtin".into() };
        let themes = vec![theme(LIGHT, "Light", Theme::LIGHT), theme(DARK, "Dark", Theme::of(rgb(0x141416), rgb(0xF4F4F5), LIME))];
        let mut r = Registry { themes, wallpapers: Vec::new(), color_pairs: Vec::new(), sounds: vec![sound], pieces: Vec::new(), patterns: Pattern::built_in() };

        macro_rules! painting {
            ($file:literal) => {
                WallpaperSource::Painting(include_bytes!(concat!("../assets/wallpapers/", $file, ".jpg")))
            };
        }
        let wallpapers = [
            ("paper", "Paper", WallpaperSource::Paper, Palette::new(0xFFFFFF, 0x0F0F10, 0x0F0F10), 0.0),
            ("moss", "Moss", WallpaperSource::Moss, Palette::new(0x10261E, 0xFF9C7D, 0xFFDD8F), 0.0),
            ("misty-hills", "Misty hills", painting!("misty-hills"), Palette::new(0x121D22, 0xFFA283, 0xFFE7B0), 0.20),
            ("pines", "Pines", painting!("pines"), Palette::new(0x0F1B18, 0xFFA983, 0xF6EBBE), 0.16),
            ("still-water", "Still water", painting!("still-water"), Palette::new(0x0F202B, 0xFFABA3, 0xFFEBB5), 0.24),
            ("dunes", "Dunes", painting!("dunes"), Palette::new(0x23120F, 0x93E0D0, 0xFFEBC0), 0.30),
            ("afternoon", "Afternoon", painting!("afternoon"), Palette::new(0x1C1411, 0xFF9E7C, 0xFFE3A1), 0.0),
            ("marbled-ink", "Marbled ink", painting!("marbled-ink"), Palette::new(0x12152A, 0xFFA0B2, 0xFFE2A0), 0.05),
            ("plain", "Plain", WallpaperSource::Plain, Palette::new(0x15181A, 0xFF9C7D, 0xFFDD8F), 0.0),
        ];
        for (slug, name, source, palette, dark) in wallpapers {
            r.wallpapers.push(WallpaperDef { id: format!("builtin.{slug}"), name: name.into(), source, origin: "builtin".into(), palette, dark });
        }

        // easy arrangements of tunes that belong to everyone; `make.py` beside
        // them writes them
        macro_rules! starter {
            ($file:literal) => {
                include_bytes!(concat!("../assets/starters/", $file, ".musicxml"))
            };
        }
        let starters: [(&str, &str, &'static [u8]); 4] = [
            ("Twinkle, Twinkle, Little Star", "French folk song, easy", starter!("twinkle")),
            ("Ode to Joy", "Ludwig van Beethoven, easy", starter!("ode-to-joy")),
            ("Minuet in G", "Christian Petzold, first part", starter!("minuet")),
            ("Für Elise", "Ludwig van Beethoven, the beginning", starter!("fur-elise")),
        ];
        for (title, composer, bytes) in starters {
            r.pieces.extend(PieceOffer::new(title, composer, PieceSource::Bundled(bytes), "builtin"));
        }

        let pair = |left, right| HandColours::Pair(ColorPair { left: rgb(left), right: rgb(right) });
        let pairs = [
            ("match", "Match the wallpaper", HandColours::FromWallpaper),
            ("ink", "Black and white", HandColours::OneColour),
            ("coral-gold", "Coral and gold", pair(0xFF9C7D, 0xFFDD8F)),
            ("mint-cream", "Mint and cream", pair(0x93E0D0, 0xFFEBC0)),
            ("rose-butter", "Rose and butter", pair(0xFFA0B2, 0xFFE7A6)),
            ("lilac-lime", "Lilac and lime", pair(0xCDBBFA, 0xDDF0A2)),
        ];
        for (slug, name, colours) in pairs {
            r.color_pairs.push(ColorPairDef {
                id: format!("builtin.{slug}"),
                name: name.into(),
                colours,
                origin: "builtin".into(),
            });
        }
        r
    }

    /// The nearest of today's colour pairs to one that has been replaced.
    pub fn renamed_pair(id: &str) -> Option<&'static str> {
        Some(match id {
            "builtin.teal-cream" | "builtin.leaf-ivory" => "builtin.mint-cream",
            "builtin.rose-peach" => "builtin.rose-butter",
            "builtin.sky-lilac" => "builtin.lilac-lime",
            _ => return None,
        })
    }

    pub fn wallpaper(&self, id: &str) -> Option<&WallpaperDef> {
        self.wallpapers.iter().find(|w| w.id == id)
    }

    pub fn color_pair(&self, id: &str) -> Option<&ColorPairDef> {
        self.color_pairs.iter().find(|c| c.id == id)
    }

    pub fn add_theme(&mut self, def: ThemeDef) {
        self.themes.retain(|t| t.id != def.id);
        self.themes.push(def);
    }

    pub fn add_wallpaper(&mut self, def: WallpaperDef) {
        // a later registration with the same id replaces the earlier one
        self.wallpapers.retain(|w| w.id != def.id);
        self.wallpapers.push(def);
    }

    pub fn sound(&self, id: &str) -> Option<&SoundDef> {
        self.sounds.iter().find(|s| s.id == id)
    }

    pub fn add_sound(&mut self, def: SoundDef) {
        self.sounds.retain(|s| s.id != def.id);
        self.sounds.push(def);
    }

    pub fn pattern(&self, id: &str) -> Option<&Rc<Pattern>> {
        self.patterns.iter().find(|p| p.id == id)
    }

    /// Yours come first, then those of the app, then what extensions bring.
    pub fn add_pattern(&mut self, pattern: Rc<Pattern>) {
        self.patterns.retain(|p| p.id != pattern.id);
        let yours = |p: &Pattern| p.origin == "user";
        let at = if yours(&pattern) { self.patterns.partition_point(|p| yours(p) && p.name.to_lowercase() <= pattern.name.to_lowercase()) } else { self.patterns.len() };
        self.patterns.insert(at, pattern);
    }

    /// drop everything the extensions brought
    pub fn only_ours(&mut self) {
        let ours = |origin: &str| origin == "builtin" || origin == "user";
        self.themes.retain(|t| ours(&t.origin));
        self.wallpapers.retain(|w| ours(&w.origin));
        self.color_pairs.retain(|c| ours(&c.origin));
        self.sounds.retain(|s| ours(&s.origin));
        self.pieces.retain(|p| ours(&p.origin));
        self.patterns.retain(|p| ours(&p.origin));
    }

    pub fn add_color_pair(&mut self, def: ColorPairDef) {
        self.color_pairs.retain(|c| c.id != def.id);
        self.color_pairs.push(def);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starters_are_whole_pieces_for_two_hands() {
        use crate::midi::Hand;
        let offers = Registry::with_builtins().pieces;
        let expected = [("Twinkle, Twinkle, Little Star", 12), ("Ode to Joy", 16), ("Minuet in G", 16), ("Für Elise", 17)];
        assert_eq!(offers.len(), expected.len());
        for (offer, (title, bars)) in offers.iter().zip(expected) {
            assert_eq!(offer.title, title);
            let score = crate::musicxml::read_musicxml(&offer.read().unwrap()).unwrap();
            assert_eq!(crate::render::sheet_model::engrave(&score).bars, bars, "{title}");
            assert!([Hand::L, Hand::R].iter().all(|h| score.notes.iter().any(|n| n.hand == *h)), "{title}");
            // hands that lie still: no one stretches further than an octave
            for n in &score.notes {
                let together = score.notes.iter().filter(|o| o.tick_on == n.tick_on && o.hand == n.hand);
                assert!(together.clone().all(|o| o.p.abs_diff(n.p) <= 12), "{title}");
            }
        }
    }
}
