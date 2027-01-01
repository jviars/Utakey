//! The sections of Settings that are about the app itself: what it does with
//! the window, its keys, what is yours in it, and who to thank for it.

use macroquad::prelude::*;

use super::extensions::{show, visit};
use super::{parts, tall_row, Page};
use crate::app::App;
use crate::extension::{config_dir, licences};
use crate::i18n::{say, LanguageChoice};
use crate::menubar;
use crate::render::gfx::Shape;
use crate::render::palette::SOFT;
use crate::render::theme::theme;
use crate::render::words::Weight;
use crate::settings::Quality;
use crate::ui::Icon;

pub(super) fn general(app: &mut App, page: &mut Page) {
    let languages = LanguageChoice::ALL.map(|language| (language, language.name()));
    if page.pick(say("Language"), say("The words of the app. System follows this computer."), &languages, &mut app.settings.language) {
        app.language_changed();
        app.unsaved = true;
    }
    let mut changed = page.switch(say("Hide the top bar while playing"), say("It comes back when you move the mouse. In full screen it always hides."), &mut app.settings.focus);
    let mut fills = app.full_screen;
    if page.switch(say("Fill the screen"), "", &mut fills) {
        app.toggle_full_screen();
    }
    changed |= page.switch(say("Names beside the icons at the side"), "", &mut app.settings.sidebar);
    changed |= page.switch(say("Keep the screen awake"), say("While the music plays, and while you do."), &mut app.settings.stay_awake);
    let hint = if cfg!(target_os = "macos") { say("What opens and slides is simply there. Your Mac's own switch for this counts as well.") } else { say("What opens and slides is simply there.") };
    changed |= page.switch(say("Less motion"), hint, &mut app.settings.less_motion);
    let qualities = [(Quality::Best, say("Best")), (Quality::Fast, say("Fast"))];
    changed |= page.pick(say("Graphics"), say("Fast is for when the notes stutter: a plainer picture, without weather, sparks or shadows."), &qualities, &mut app.settings.quality);
    if app.settings.quality != app.opened_with {
        page.note(say("How sharp everything is changes when you next open the app."));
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
    for (heading, keys) in [(say("Anywhere"), ANYWHERE), (say("While a piece is open"), PLAYING), (say("The typing keys as a piano"), TYPING), (say("In the Studio"), STUDIO)] {
        group(page, heading);
        for (does, caps) in keys {
            let caps = caps.iter().map(|cap| key_cap(cap)).collect::<Vec<_>>();
            row(page, shortcut_does(does), &caps);
        }
        if heading == say("The typing keys as a piano") && !app.settings.virtual_piano {
            page.note(say("These are switched off now. Keyboard has the switch."));
        }
    }
    for (menu, lines) in menus {
        group(page, &menu);
        for (does, caps) in lines {
            let caps = caps.into_iter().map(|cap| (cap, false)).collect::<Vec<_>>();
            row(page, &does, &caps);
        }
    }
}

/// what a shortcut does, with every English source visible to the tables.
/// The arrays above stay compact and machine-stable; this is where they become
/// interface text.
fn shortcut_does(does: &'static str) -> &'static str {
    match does {
        "Fill the screen, or leave it" => say("Fill the screen, or leave it"),
        "Close what is open, or go back" => say("Close what is open, or go back"),
        "Play and pause" => say("Play and pause"),
        "Wind back and forth" => say("Wind back and forth"),
        "One note back or on" => say("One note back or on"),
        "Faster and slower" => say("Faster and slower"),
        "From the beginning" => say("From the beginning"),
        "Upper row" => say("Upper row"),
        "Lower row, an octave below" => say("Lower row, an octave below"),
        "Black keys" => say("Black keys"),
        "An octave lower, or higher" => say("An octave lower, or higher"),
        "Sustain pedal" => say("Sustain pedal"),
        "The same, where no music plays" => say("The same, where no music plays"),
        "Move notes, or wind" => say("Move notes, or wind"),
        "By an octave, or a bar" => say("By an octave, or a bar"),
        "Remove what is chosen" => say("Remove what is chosen"),
        other => other,
    }
}

/// a key's name, or one of the small words between keys. The key names stay as
/// they are written on the keys; only the words between them translate.
fn key_cap(cap: &'static str) -> (String, bool) {
    let word = match cap {
        "to" => say("to"),
        "and" => say("and"),
        "those" => say("those"),
        other => other,
    };
    (word.into(), matches!(cap, "to" | "and" | "those"))
}

/// what a key does, and at the end of the line the key itself
fn row(page: &mut Page, does: &str, caps: &[(String, bool)]) {
    const H: f32 = 34.0;
    let names: Vec<&str> = caps.iter().map(|(cap, _)| cap.as_str()).collect();
    if !page.finds(&[&[does], &names[..]].concat()) {
        return;
    }
    let (y, mut right) = (page.y, page.x + page.w);
    let ui = &mut *page.ui;
    for (cap, plain) in caps.iter().rev() {
        let wide = ui.fonts.width(cap, 12.5, Weight::Medium);
        let w = if *plain { wide + 4.0 } else { (wide + 16.0).max(25.0) };
        let key = Rect::new((right - w).round(), y + 4.0, w.round(), 25.0);
        if !plain {
            let shape = Shape::new(key, 7.0);
            shape.fill(theme().panel);
            shape.outline(1.0, theme().edge);
        }
        ui.centred(cap, key.x + key.w / 2.0, key.y + 12.5, 12.5, Weight::Medium, if *plain { SOFT } else { 1.0 });
        right = key.x - 5.0;
    }
    let room = right - page.x - 10.0;
    ui.text(&ui.fonts.fit(does, 14.0, Weight::Regular, room), page.x, y + 21.5, 14.0, Weight::Regular, 1.0);
    page.y += H;
}

// ---- what is yours ----

pub(super) fn data(app: &mut App, page: &mut Page) {
    let (pieces, songs) = (app.library.pieces.len(), app.studio.songs().len());
    let pieces_words = crate::say!("{n} pieces", n = pieces);
    let words = if songs == 0 {
        crate::say!("{pieces}, with your grades and recordings. All of it is on this computer and nowhere else.", pieces = pieces_words)
    } else {
        let songs_words = crate::say!("{n} songs in the Studio", n = songs);
        crate::say!("{pieces} and {songs}, with your grades and recordings. All of it is on this computer and nowhere else.", pieces = pieces_words, songs = songs_words)
    };
    page.fact(&words);
    if page.buttons(&[(None, say("Show the files"))]).is_some() {
        show(app, &config_dir());
    }

    page.rule();
    page.heading(say("Back up"));
    match page.buttons(&[(Some(Icon::Archive), say("Back up")), (None, say("Restore a backup"))]) {
        Some(0) => app.back_up(),
        Some(_) => app.choose_backup(),
        None => {}
    }
    page.note(say("One file with your pieces, songs, recordings, grades and settings, to keep somewhere safe or to take to another computer. Extensions and downloaded pianos aren't in it."));

    page.rule();
    page.heading(say("Start over"));
    if page.buttons(&[(None, say("Reset the settings"))]).is_some() {
        app.reset_settings();
    }
    page.note(say("Everything in Settings is as it was on the first day. Your pieces, your own colours and picture, and your extensions stay."));
}

// ---- who to thank ----

struct Thanks {
    what: &'static str,
    who: &'static str,
    page: &'static str,
}

/// The long version is `assets/ATTRIBUTION.md`, which comes with the app.
const THANKS: [Thanks; 7] = [
    Thanks { what: "Canon in D", who: "Johann Pachelbel, typeset by Alberto Simões for the Mutopia Project. CC BY 4.0", page: "https://www.mutopiaproject.org" },
    Thanks { what: "Upright Piano KW", who: "The piano that comes with the app, recorded by Gonzalo and Roberto for FreePats. In the public domain (CC0)", page: "https://freepats.zenvoid.org/Piano/acoustic-grand-piano.html" },
    Thanks { what: "Bravura", who: "The signs of the sheet music, by Steinberg Media Technologies. SIL Open Font License 1.1", page: "https://github.com/steinbergmedia/bravura" },
    Thanks { what: "Inter", who: "The letters everywhere else, by Rasmus Andersson. SIL Open Font License 1.1", page: "https://rsms.me/inter" },
    Thanks { what: "Noto Sans JP", who: "The Japanese letters, by the Noto Project authors. SIL Open Font License 1.1", page: "https://github.com/notofonts/noto-cjk" },
    Thanks { what: "RTen", who: "Runs what turns MP3 into MIDI, by Robert Knight", page: "https://github.com/robertknight/rten" },
    Thanks { what: "Symphonia", who: "Reads the recordings for it, by Philip Deljanov. Mozilla Public License 2.0", page: "https://github.com/pdeljanov/Symphonia" },
];

/// what a row thanks somebody for, and the words around their names
fn thanked(each: &Thanks) -> (&'static str, &'static str) {
    match each.what {
        "Canon in D" => (say("Canon in D"), say("Johann Pachelbel, typeset by Alberto Simões for the Mutopia Project. CC BY 4.0")),
        "Upright Piano KW" => (say("Upright Piano KW"), say("The piano that comes with the app, recorded by Gonzalo and Roberto for FreePats. In the public domain (CC0)")),
        "Bravura" => (say("Bravura"), say("The signs of the sheet music, by Steinberg Media Technologies. SIL Open Font License 1.1")),
        "Inter" => (say("Inter"), say("The letters everywhere else, by Rasmus Andersson. SIL Open Font License 1.1")),
        "Noto Sans JP" => (say("Noto Sans JP"), say("The Japanese letters, by the Noto Project authors. SIL Open Font License 1.1")),
        "RTen" => (say("RTen"), say("Runs what turns MP3 into MIDI, by Robert Knight")),
        "Symphonia" => (say("Symphonia"), say("Reads the recordings for it, by Philip Deljanov. Mozilla Public License 2.0")),
        other => (other, each.who),
    }
}

pub(super) fn about(app: &mut App, page: &mut Page) {
    let version = crate::say!("Version {version}", version = env!("CARGO_PKG_VERSION"));
    if page.finds(&["Utakey", &version]) {
        let w = app.mark.draw(page.x + 22.0, page.y + 4.0, 40.0);
        let x = page.x + 22.0 + w / 2.0 + 16.0;
        page.ui.text("Utakey", x, page.y + 21.0, 20.0, Weight::Semi, 1.0);
        page.ui.text(&version, x, page.y + 42.0, 13.0, Weight::Regular, SOFT);
        page.y += 64.0;
    }
    page.rule();
    page.heading(say("With thanks"));
    for each in &THANKS {
        let (what, who) = thanked(each);
        if page.finds(&[what, who]) && tall_row(page, what, who, "", false, 0.0) {
            visit(app, each.page);
        }
    }
    page.y += 4.0;
    page.fact(say("Pianos you can download have their makers' names beside them, in Sound."));
    if let Some(folder) = licences() {
        if page.buttons(&[(None, say("Read the licences"))]).is_some() {
            show(app, &folder);
        }
    }
}
