//! What the app wears, and which of its parts show. You choose both in
//! Settings; an extension may change them too, for as long as it is on.

use super::App;
use crate::i18n::say;
use crate::motion::{settle, towards};
use crate::registry::{HandColours, WallpaperSource, DARK, LIGHT, LIKE_SYSTEM, YOUR_THEME};
use crate::render::palette::Palette;
use crate::render::theme::{hex, theme, wear, Colours, Theme};

/// a part of the app that can be put away
pub struct Part {
    pub id: &'static str,
    /// its stable English name, also used by callers outside the interface
    pub name: &'static str,
    /// on Home, or while a piece plays?
    pub home: bool,
}

impl Part {
    /// what you read where it can be hidden
    pub fn label(&self) -> &'static str {
        match self.name {
            "The piece you left off at" => say("The piece you left off at"),
            "Search" => say("Search"),
            "Recent pieces at the side" => say("Recent pieces at the side"),
            "This week's practice" => say("This week's practice"),
            "Name of the piece" => say("Name of the piece"),
            "Record button" => say("Record button"),
            "Timeline" => say("Timeline"),
            "How you are doing, over the notes" => say("How you are doing, over the notes"),
            other => other,
        }
    }
}

const fn part(id: &'static str, name: &'static str, home: bool) -> Part {
    Part { id, name, home }
}

/// none of these is the only way to anything
pub const PARTS: [Part; 8] = [
    part("card", "The piece you left off at", true),
    part("search", "Search", true),
    part("recent", "Recent pieces at the side", true),
    part("week", "This week's practice", true),
    part("names", "Name of the piece", false),
    part("record", "Record button", false),
    part("timeline", "Timeline", false),
    part("score", "How you are doing, over the notes", false),
];

/// going over from one theme to the next
#[derive(Default)]
pub(super) struct Wardrobe {
    from: Option<Theme>,
    to: Option<Theme>,
    along: f32,
    /// your own colours while one of them is still being typed
    draft: Option<Colours>,
    /// is the computer itself set to dark? And when it was asked last
    dark_outside: bool,
    asked_at: Option<f64>,
}

/// how often to look what the computer wears, in seconds
const LOOK_OUTSIDE: f64 = 2.0;

/// a theme there is to choose
pub struct ThemeChoice {
    pub id: String,
    /// what people read, translated
    pub name: String,
    /// the stable English name extensions and assistants use
    pub machine: String,
    /// what it looks like: two for one that is now this, now that, and nothing
    /// while there is none yet
    pub looks: Vec<Theme>,
}

impl App {
    /// what everything should be drawn in
    fn chosen_theme(&self) -> Theme {
        self.panels.theme().or_else(|| self.your_theme()).unwrap_or(Theme::LIGHT)
    }

    /// the one chosen in Settings, if it can be read
    fn your_theme(&self) -> Option<Theme> {
        let wanted = match self.settings.theme_id.as_str() {
            YOUR_THEME => return self.settings.own_theme.as_ref()?.theme().ok(),
            LIKE_SYSTEM => if self.wardrobe.dark_outside { DARK } else { LIGHT },
            id => id,
        };
        self.registry.themes.iter().find(|t| t.id == wanted).map(|t| t.theme)
    }

    /// all the themes there are: the two of the app and whichever of them the
    /// computer wears, those of extensions, and your own
    pub fn themes(&self) -> Vec<ThemeChoice> {
        let known = |id: &str| self.registry.themes.iter().find(|t| t.id == id).map(|t| t.theme);
        let mut all: Vec<ThemeChoice> = self.registry.themes.iter().map(|t| ThemeChoice { id: t.id.clone(), name: t.display_name().to_string(), machine: t.name.clone(), looks: vec![t.theme] }).collect();
        let after = all.iter().position(|t| t.id == DARK).map_or(0, |i| i + 1);
        let both = [LIGHT, DARK].into_iter().filter_map(known).collect();
        all.insert(after, ThemeChoice { id: LIKE_SYSTEM.into(), name: say("System").into(), machine: "System".into(), looks: both });
        let own = self.settings.own_theme.as_ref().and_then(|own| own.theme().ok());
        all.push(ThemeChoice { id: YOUR_THEME.into(), name: say("Your own").into(), machine: "Your own".into(), looks: own.into_iter().collect() });
        all
    }

    /// The theme you chose. One that came with an extension you took away
    /// again gives way to the light one, and is back when the extension is.
    pub fn theme_id(&self) -> &str {
        if self.your_theme().is_some() { &self.settings.theme_id } else { LIGHT }
    }

    /// what you choose yourself counts, whatever an extension has put on
    pub fn choose_theme(&mut self, id: &str) {
        if id == YOUR_THEME && self.settings.own_theme.is_none() {
            // it starts out as what is there now
            let now = theme();
            self.settings.own_theme = Some(Colours { page: hex(now.page), accent: Some(hex(now.accent)), ..Default::default() });
        }
        self.settings.theme_id = id.into();
        self.wardrobe.draft = None;
        self.wardrobe.asked_at = None;
        self.panels.undress();
        self.unsaved = true;
    }

    /// your own colours, as far as they are typed
    pub fn own_colours(&self) -> Option<Colours> {
        self.wardrobe.draft.clone().or_else(|| self.settings.own_theme.clone())
    }

    /// wear these if they can be read; until then it stays as it is
    pub fn set_own_colours(&mut self, colours: Colours) {
        if colours.theme().is_ok() {
            self.settings.own_theme = Some(colours);
            self.choose_theme(YOUR_THEME);
        } else {
            self.wardrobe.draft = Some(colours);
        }
    }

    /// Once a frame, before anything is drawn. A new theme comes on like the
    /// light of a room, not from one frame to the next.
    pub fn dress(&mut self, step: f32) {
        let now = macroquad::miniquad::date::now();
        if self.settings.theme_id == LIKE_SYSTEM && self.wardrobe.asked_at.is_none_or(|at| now - at > LOOK_OUTSIDE) {
            (self.wardrobe.dark_outside, self.wardrobe.asked_at) = (crate::window::dark_outside(), Some(now));
        }
        let wanted = self.chosen_theme();
        let wardrobe = &mut self.wardrobe;
        if wardrobe.to != Some(wanted) {
            // the first one is simply there
            wardrobe.along = if wardrobe.to.is_none() { 1.0 } else { 0.0 };
            (wardrobe.from, wardrobe.to) = (Some(theme()), Some(wanted));
        }
        wardrobe.along = towards(wardrobe.along, 1.0, step, 9.0);
        let from = wardrobe.from.unwrap_or(wanted);
        wear(if wardrobe.along > 0.995 { wanted } else { Theme::between(&from, &wanted, settle(wardrobe.along)) });
    }

    /// is this part of the app to be seen?
    pub fn shows(&self, part: &str) -> bool {
        !self.settings.hidden.iter().any(|h| h == part) && !self.panels.hides(part)
    }

    /// put away or brought back by you, whatever an extension did with it
    pub fn show_part(&mut self, part: &str, shown: bool) {
        self.settings.hidden.retain(|h| h != part);
        if shown {
            self.panels.reveal(part);
        } else {
            self.settings.hidden.push(part.into());
        }
        self.unsaved = true;
    }

    /// The colours that come with the wallpaper. Paper is of the same paper as
    /// the page, whatever that is made of.
    pub fn ground(&self) -> Palette {
        let def = self.wallpaper();
        if !matches!(def.source, WallpaperSource::Paper) {
            return def.palette;
        }
        let page = Palette { ground: theme().page, ..def.palette };
        Palette { left: page.line(), right: page.line(), ..page }
    }

    /// the wallpaper's colours, with your own for the hands if you chose some
    pub fn palette(&self) -> Palette {
        let colours = self.registry.color_pair(&self.settings.color_pair_id).map_or(HandColours::FromWallpaper, |def| def.colours);
        colours.on(self.ground())
    }

    /// Wear these colours. `keep` makes them yours, in place of the ones you
    /// had; else they go when the extension does. None takes them off.
    pub(super) fn wear_colours(&mut self, by: &str, colours: Option<Colours>, keep: bool) -> Result<(), String> {
        let theme = colours.as_ref().map(Colours::theme).transpose()?;
        match (colours, keep) {
            (Some(colours), true) => {
                self.settings.own_theme = Some(colours);
                self.choose_theme(YOUR_THEME);
            }
            (None, true) => self.choose_theme(LIGHT),
            (_, false) => self.panels.dress(by, theme),
        }
        Ok(())
    }

    /// put these parts away while the extension is on
    pub(super) fn hide_parts(&mut self, by: &str, parts: &[String]) -> Result<(), String> {
        let find = |id: &String| PARTS.iter().find(|p| p.id == id).map(|p| p.id).ok_or_else(|| format!("there is no part “{id}”. There are {}", PARTS.map(|p| p.id).join(", ")));
        let parts = parts.iter().map(find).collect::<Result<_, _>>()?;
        self.panels.hide(by, parts);
        Ok(())
    }
}
