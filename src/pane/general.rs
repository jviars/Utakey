//! The sections of Settings that are about the app itself: what it does with
//! the window, its keys, what is yours in it, and who to thank for it.

use macroquad::prelude::*;

use super::extensions::{show, visit};
use super::{parts, tall_row, Page};
use crate::app::App;
use crate::extension::{config_dir, licences};
use crate::menubar;
use crate::render::gfx::Shape;
use crate::render::palette::SOFT;
use crate::render::theme::theme;
use crate::render::words::Weight;
use crate::settings::Quality;
use crate::ui::Icon;

pub(super) fn general(app: &mut App, page: &mut Page) {
    let mut changed = page.switch("Hide the top bar while playing", "It comes back when you move the mouse. In full screen it always hides.", &mut app.settings.focus);
    let mut fills = app.full_screen;
    if page.switch("Fill the screen", "", &mut fills) {
        app.toggle_full_screen();
    }
    changed |= page.switch("Names beside the icons at the side", "", &mut app.settings.sidebar);
    changed |= page.switch("Keep the screen awake", "While the music plays, and while you do.", &mut app.settings.stay_awake);
    let hint = if cfg!(target_os = "macos") { "What opens and slides is simply there. Your Mac's own switch for this counts as well." } else { "What opens and slides is simply there." };
    changed |= page.switch("Less motion", hint, &mut app.settings.less_motion);
    let qualities = [(Quality::Best, "Best"), (Quality::Fast, "Fast")];
    changed |= page.pick("Graphics", "Fast is for when the notes stutter: a plainer picture, without weather, sparks or shadows.", &qualities, &mut app.settings.quality);
    if app.settings.quality != app.opened_with {
        page.note("How sharp everything is changes when you next open the app.");
    }
    if changed {
        app.look_changed();
    }
    parts(app, page);
}

// ---- the keys ----

/// what has a key and is in no menu: what it does, and what to press. Words in
/// small letters go between the keys
type Keys = [(&'static str, &'static [&'static str])];

const ANYWHERE: &Keys = &[("Fill the screen, or leave it", &["F11"]), ("Close what is open, or go back", &["Escape"])];
const PLAYING: &Keys = &[
    ("Play and pause", &["Space"]),
    ("Wind back and forth", &["Left", "Right"]),
    ("One note back or on", &["Shift", "Left", "Right"]),
    ("Faster and slower", &["Up", "Down"]),
    ("From the beginning", &["Home"]),
];
const TYPING: &Keys = &[
    ("Upper row", &["Q", "to", "P"]),
    ("Lower row, an octave below", &["Z", "to", "M"]),
    ("Black keys", &["2", "to", "0", "and", "S", "to", "J"]),
    ("An octave lower, or higher", &[",", "."]),
    ("Sustain pedal", &["Tab"]),
    ("The same, where no music plays", &["Space"]),
];
const STUDIO: &Keys = &[
    ("Play and pause", &["Space"]),
    ("Move notes, or wind", &["Left", "Right", "Up", "Down"]),
    ("By an octave, or a bar", &["Shift", "and", "those"]),
    ("Remove what is chosen", &["Delete"]),
    ("From the beginning", &["Home"]),
];

/// all the keys there are, those of the menus and of extensions first
pub(super) fn shortcuts(app: &mut App, page: &mut Page) {
    let menus = menubar::shortcuts(&menubar::menus(app, page.ui));
    let mut first = true;
    let mut group = |page: &mut Page, heading: &str| {
        if !std::mem::take(&mut first) {
            page.y += 10.0;
        }
        page.heading(heading);
    };
    for (heading, keys) in [("Anywhere", ANYWHERE), ("While a piece is open", PLAYING), ("The typing keys as a piano", TYPING), ("In the Studio", STUDIO)] {
        group(page, heading);
        for (does, caps) in keys {
            row(page, does, &caps.iter().map(|cap| cap.to_string()).collect::<Vec<_>>());
        }
        if heading == "The typing keys as a piano" && !app.settings.virtual_piano {
            page.note("These are switched off now. Keyboard has the switch.");
        }
    }
    for (menu, lines) in menus {
        group(page, &menu);
        for (does, caps) in lines {
            row(page, &does, &caps);
        }
    }
}

/// what a key does, and at the end of the line the key itself
fn row(page: &mut Page, does: &str, caps: &[String]) {
    const H: f32 = 34.0;
    if !page.finds(&[&[does], &caps.iter().map(String::as_str).collect::<Vec<_>>()[..]].concat()) {
        return;
    }
    let (y, mut right) = (page.y, page.x + page.w);
    let ui = &mut *page.ui;
    for cap in caps.iter().rev() {
        let plain = cap.len() > 1 && cap.chars().all(|c| c.is_ascii_lowercase());
        let wide = ui.fonts.width(cap, 12.5, Weight::Medium);
        let w = if plain { wide + 4.0 } else { (wide + 16.0).max(25.0) };
        let key = Rect::new((right - w).round(), y + 4.0, w.round(), 25.0);
        if !plain {
            let shape = Shape::new(key, 7.0);
            shape.fill(theme().panel);
            shape.outline(1.0, theme().edge);
        }
        ui.centred(cap, key.x + key.w / 2.0, key.y + 12.5, 12.5, Weight::Medium, if plain { SOFT } else { 1.0 });
        right = key.x - 5.0;
    }
    let room = right - page.x - 10.0;
    ui.text(&ui.fonts.fit(does, 14.0, Weight::Regular, room), page.x, y + 21.5, 14.0, Weight::Regular, 1.0);
    page.y += H;
}

// ---- what is yours ----

pub(super) fn data(app: &mut App, page: &mut Page) {
    let count = |n: usize, one: &str, more: &str| format!("{n} {}", if n == 1 { one } else { more });
    let (pieces, songs) = (app.library.pieces.len(), app.studio.songs().len());
    page.fact(&format!(
        "{}{}, with your grades and recordings. All of it is on this computer and nowhere else.",
        count(pieces, "piece", "pieces"),
        if songs == 0 { String::new() } else { format!(" and {}", count(songs, "song in the Studio", "songs in the Studio")) }
    ));
    if page.buttons(&[(None, "Show the files")]).is_some() {
        show(app, &config_dir());
    }

    page.rule();
    page.heading("Back up");
    match page.buttons(&[(Some(Icon::Archive), "Back up"), (None, "Restore a backup")]) {
        Some(0) => app.back_up(),
        Some(_) => app.choose_backup(),
        None => {}
    }
    page.note("One file with your pieces, songs, recordings, grades and settings, to keep somewhere safe or to take to another computer. Extensions and downloaded pianos aren't in it.");

    page.rule();
    page.heading("Start over");
    if page.buttons(&[(None, "Reset the settings")]).is_some() {
        app.reset_settings();
    }
    page.note("Everything in Settings is as it was on the first day. Your pieces, your own colours and picture, and your extensions stay.");
}

// ---- who to thank ----

struct Thanks {
    what: &'static str,
    who: &'static str,
    page: &'static str,
}

/// The long version is `assets/ATTRIBUTION.md`, which comes with the app.
const THANKS: [Thanks; 6] = [
    Thanks { what: "Canon in D", who: "Johann Pachelbel, typeset by Alberto Simões for the Mutopia Project. CC BY 4.0", page: "https://www.mutopiaproject.org" },
    Thanks { what: "Upright Piano KW", who: "The piano that comes with the app, recorded by Gonzalo and Roberto for FreePats. In the public domain (CC0)", page: "https://freepats.zenvoid.org/Piano/acoustic-grand-piano.html" },
    Thanks { what: "Bravura", who: "The signs of the sheet music, by Steinberg Media Technologies. SIL Open Font License 1.1", page: "https://github.com/steinbergmedia/bravura" },
    Thanks { what: "Inter", who: "The letters everywhere else, by Rasmus Andersson. SIL Open Font License 1.1", page: "https://rsms.me/inter" },
    Thanks { what: "RTen", who: "Runs what turns MP3 into MIDI, by Robert Knight", page: "https://github.com/robertknight/rten" },
    Thanks { what: "Symphonia", who: "Reads the recordings for it, by Philip Deljanov. Mozilla Public License 2.0", page: "https://github.com/pdeljanov/Symphonia" },
];

pub(super) fn about(app: &mut App, page: &mut Page) {
    let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
    if page.finds(&["Utakey", &version]) {
        let w = app.mark.draw(page.x + 22.0, page.y + 4.0, 40.0);
        let x = page.x + 22.0 + w / 2.0 + 16.0;
        page.ui.text("Utakey", x, page.y + 21.0, 20.0, Weight::Semi, 1.0);
        page.ui.text(&version, x, page.y + 42.0, 13.0, Weight::Regular, SOFT);
        page.y += 64.0;
    }
    page.rule();
    page.heading("With thanks");
    for each in &THANKS {
        if page.finds(&[each.what, each.who]) && tall_row(page, each.what, each.who, "", false, 0.0) {
            visit(app, each.page);
        }
    }
    page.y += 4.0;
    page.fact("Pianos you can download have their makers' names beside them, in Sound.");
    if let Some(folder) = licences() {
        if page.buttons(&[(None, "Read the licences")]).is_some() {
            show(app, &folder);
        }
    }
}
