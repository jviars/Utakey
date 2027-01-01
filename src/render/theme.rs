//! What the page and its controls are made of: a handful of colours with a
//! part to play. Black on white unless you choose otherwise. Everything that
//! is drawn asks here, so a theme reaches the whole app at once.

use std::cell::Cell;

use macroquad::prelude::{vec3, Color, WHITE};
use serde::{Deserialize, Serialize};

use crate::registry::hex_color;
use crate::render::gfx::{mix, rgb};
use crate::render::palette::{JET, LIME};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Theme {
    /// the paper everything is on, and words on black buttons
    pub page: Color,
    /// the bar down the side of Home: the page itself, unless a theme says so
    pub bar: Color,
    /// the side of Settings, and what is barely set off from the page
    pub side: Color,
    /// cards that sit in the page
    pub panel: Color,
    /// what is chosen, and what is under the mouse
    pub chosen: Color,
    /// thin lines between things
    pub line: Color,
    /// the edge of a button or a field
    pub edge: Color,
    /// a bar with nothing in it yet
    pub idle: Color,
    /// words, sheet music, and buttons that ask to be pressed
    pub ink: Color,
    /// those buttons under the mouse
    pub ink_lit: Color,
    /// and while they are pressed
    pub ink_held: Color,
    /// here and now: the bar you are in, the keys that sound
    pub accent: Color,
    /// around it on something light, where it would be hard to see without
    pub accent_edge: Color,
}

impl Theme {
    pub const LIGHT: Theme = Theme {
        page: WHITE,
        bar: WHITE,
        side: rgb(0xFAFAFA),
        panel: rgb(0xF5F5F6),
        chosen: rgb(0xEFEFF0),
        line: rgb(0xE9E9EB),
        edge: rgb(0xDEDEE1),
        idle: rgb(0xC9C9CE),
        ink: JET,
        ink_lit: rgb(0x2B2B2E),
        ink_held: rgb(0x3D3D41),
        accent: LIME,
        accent_edge: rgb(0x8FB500),
    };

    /// all of it from three colours, as far apart as in the light one
    pub fn of(page: Color, ink: Color, accent: Color) -> Theme {
        // the eye sees less of a step in the dark
        let far = if is_dark(page) { 1.45 } else { 1.0 };
        let grey = |k: f32| mix(page, ink, k * far);
        Theme {
            page,
            bar: page,
            side: grey(0.021),
            panel: grey(0.042),
            chosen: grey(0.067),
            line: grey(0.092),
            edge: grey(0.138),
            idle: grey(0.225),
            ink,
            ink_lit: mix(ink, page, 0.117),
            ink_held: mix(ink, page, 0.192),
            accent,
            accent_edge: Color { a: 1.0, ..mix(accent, JET, 0.3) },
        }
    }

    pub fn is_dark(&self) -> bool {
        is_dark(self.page)
    }

    /// the accent as a ground for words and notes, which must still be read
    pub fn marker(&self) -> Color {
        if self.is_dark() { mix(self.page, self.accent, 0.42) } else { self.accent }
    }

    /// on the way from one to another
    pub fn between(a: &Theme, b: &Theme, k: f32) -> Theme {
        let m = |f: fn(&Theme) -> Color| mix(f(a), f(b), k);
        Theme {
            page: m(|t| t.page),
            bar: m(|t| t.bar),
            side: m(|t| t.side),
            panel: m(|t| t.panel),
            chosen: m(|t| t.chosen),
            line: m(|t| t.line),
            edge: m(|t| t.edge),
            idle: m(|t| t.idle),
            ink: m(|t| t.ink),
            ink_lit: m(|t| t.ink_lit),
            ink_held: m(|t| t.ink_held),
            accent: m(|t| t.accent),
            accent_edge: m(|t| t.accent_edge),
        }
    }
}

thread_local! {
    static WORN: Cell<Theme> = const { Cell::new(Theme::LIGHT) };
}

/// what everything is drawn in
pub fn theme() -> Theme {
    WORN.get()
}

/// draw in this from now on
pub fn wear(theme: Theme) {
    WORN.set(theme);
}

pub fn is_dark(c: Color) -> bool {
    brightness(c) < 0.18
}

/// how much light a colour gives, the way eyes count it
fn brightness(c: Color) -> f32 {
    let part = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b)
}

/// from 1, the same, to 21, black on white
pub fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (brightness(a) + 0.05, brightness(b) + 0.05);
    a.max(b) / a.min(b)
}

/// how far from each other two colours are, 0 to about 1.7
fn apart(a: Color, b: Color) -> f32 {
    vec3(a.r - b.r, a.g - b.g, a.b - b.b).length()
}

/// black, unless this is too dark for it
pub fn written_on(ground: Color) -> Color {
    if contrast(ground, JET) >= 2.6 { JET } else { WHITE }
}

/// A theme as people and extensions write it down: colours like `#0f0f10`.
/// Only the page is needed, the rest follows from it.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Colours {
    pub page: String,
    pub ink: Option<String>,
    pub accent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chosen: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle: Option<String>,
}

impl Colours {
    pub fn theme(&self) -> Result<Theme, String> {
        let read = |name: &str, text: &str| hex_color(text.trim()).ok_or(crate::say!("“{name}” must look like #0f0f10", name = name));
        let maybe = |name: &str, text: &Option<String>| text.as_ref().map(|text| read(name, text)).transpose();
        let page = read("page", &self.page)?;
        let ink = maybe("ink", &self.ink)?.unwrap_or(if contrast(page, JET) > contrast(page, WHITE) { JET } else { rgb(0xF4F4F5) });
        let mut theme = Theme::of(page, ink, maybe("accent", &self.accent)?.unwrap_or(LIME));
        for (name, text, place) in [
            ("side", &self.side, &mut theme.side),
            ("panel", &self.panel, &mut theme.panel),
            ("chosen", &self.chosen, &mut theme.chosen),
            ("line", &self.line, &mut theme.line),
            ("edge", &self.edge, &mut theme.edge),
            ("idle", &self.idle, &mut theme.idle),
        ] {
            if let Some(color) = maybe(name, text)? {
                *place = color;
            }
        }
        if self.side.is_some() {
            theme.bar = theme.side;
        }
        // the quieter words are the ink at two thirds
        for (name, ground) in [("page", page), ("side", theme.side), ("panel", theme.panel), ("chosen", theme.chosen)] {
            if contrast(mix(ground, ink, 0.62), ground) < 3.0 || contrast(ink, ground) < 6.0 {
                return Err(crate::say!("words couldn't be read on “{name}”. It must be much lighter or much darker than “ink”", name = name));
            }
        }
        // the keys are ivory whatever the page is
        for (name, ground) in [("page", page), ("the white keys", WHITE)] {
            if apart(theme.accent, ground) < 0.3 {
                return Err(crate::say!("“accent” can't be told from {name}", name = name));
            }
        }
        Ok(theme)
    }
}

/// `#0f0f10`
pub fn hex(c: Color) -> String {
    let part = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", part(c.r), part(c.g), part(c.b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(page: &str, ink: Option<&str>, accent: Option<&str>) -> Result<Theme, String> {
        Colours { page: page.into(), ink: ink.map(Into::into), accent: accent.map(Into::into), ..Default::default() }.theme()
    }

    #[test]
    fn the_rule_gives_the_light_one_back() {
        let made = Theme::of(WHITE, JET, LIME);
        let light = Theme::LIGHT;
        for (a, b) in [(made.side, light.side), (made.panel, light.panel), (made.chosen, light.chosen), (made.line, light.line), (made.edge, light.edge), (made.idle, light.idle), (made.ink_lit, light.ink_lit), (made.ink_held, light.ink_held)] {
            let off = (a.r - b.r).abs().max((a.g - b.g).abs()).max((a.b - b.b).abs());
            assert!(off < 0.025, "{} and {}", hex(a), hex(b));
        }
    }

    #[test]
    fn nothing_unreadable_is_worn() {
        assert!(read("#ffffff", None, None).is_ok_and(|t| !t.is_dark() && t.ink == JET));
        assert!(read("#131316", None, None).is_ok_and(|t| t.is_dark()));
        assert!(read("#fbf5e9", Some("#3a2a1a"), Some("#e5674b")).is_ok());
        assert!(read("#808080", None, None).is_err(), "grey is too close to both");
        assert!(read("#ffffff", Some("#dddddd"), None).unwrap_err().contains("page"));
        assert!(read("#ffffff", None, Some("#fefefe")).unwrap_err().contains("accent"));
        assert!(read("white", None, None).unwrap_err().contains("#0f0f10"));
        let odd = Colours { page: "#ffffff".into(), panel: Some("#222222".into()), ..Default::default() };
        assert!(odd.theme().unwrap_err().contains("panel"));
    }

    #[test]
    fn the_bar_is_the_page_until_a_theme_says_otherwise() {
        let plain = read("#141416", None, None).unwrap();
        assert!(plain.bar == plain.page && plain.side != plain.page);
        assert!(Theme::LIGHT.bar == Theme::LIGHT.page);
        let own = Colours { page: "#141416".into(), side: Some("#1a2034".into()), ..Default::default() }.theme().unwrap();
        assert!(own.bar == own.side && own.bar != own.page);
    }

    #[test]
    fn what_could_not_be_seen_is_refused() {
        let with = |change: fn(&mut Colours)| {
            let mut colours = Colours { page: "#141416".into(), ..Default::default() };
            change(&mut colours);
            colours.theme()
        };
        assert!(with(|_| {}).is_ok());
        assert!(with(|c| c.side = Some("#f4f4f5".into())).unwrap_err().contains("side"));
        assert!(with(|c| c.panel = Some("#f4f4f5".into())).unwrap_err().contains("panel"));
        assert!(with(|c| c.accent = Some("#141416".into())).unwrap_err().contains("page"));
        assert!(with(|c| c.accent = Some("#2a2a2e".into())).unwrap_err().contains("page"));
        assert!(with(|c| c.accent = Some("#f2f2f2".into())).unwrap_err().contains("white keys"));
        assert!(read("#ffffff", None, Some("#2b3a8c")).is_ok());
        assert!(written_on(rgb(0x2B3A8C)) == WHITE && written_on(LIME) == JET);
    }
}
