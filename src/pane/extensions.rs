//! Extensions: what there is, a page about each one, and a page for those who
//! want to make one. Beside the music they are a section of Settings, laid out
//! here; on Home they have a page of their own, in `gallery`, made of the same
//! parts.

use macroquad::prelude::*;

use super::Page;
use crate::i18n::say;
use crate::app::{App, Screen};
use crate::cards::{self, Card};
use crate::extension::{Action, Extension, Source};
use crate::fields;
use crate::panels::draw_badge;
use crate::render::gfx::{disc, fade, mix, Shape};
use crate::render::palette::SOFT;
use crate::render::words::Weight;
use crate::render::theme::theme;
use crate::ui::{draw_icon, Face, Icon};

/// lines of what a program said that are shown
const LINES: usize = 14;

#[derive(Clone, PartialEq, Default, Debug)]
pub enum View {
    #[default]
    All,
    One(String),
    Making,
}

/// gives where to go next, if something was clicked that leads there
pub fn draw(app: &mut App, page: &mut Page, view: &View) -> Option<View> {
    let one = match view {
        View::One(id) => app.extensions.iter().find(|e| e.id == *id).cloned(),
        _ => None,
    };
    match (view, one) {
        (View::Making, _) => {
            let went_back = back(page);
            making(app, page).or(went_back.then_some(View::All))
        }
        (_, Some(extension)) => about(app, page, &extension),
        _ => all(app, page),
    }
}

/// a word with an arrow, the way back
fn back(page: &mut Page) -> bool {
    let label = say("All extensions");
    let w = page.ui.fonts.width(label, 14.0, Weight::Medium);
    let rect = Rect::new(page.x - 8.0, page.y - 4.0, w + 32.0, 32.0);
    let strength = SOFT + (1.0 - SOFT) * page.ui.hover(rect);
    draw_icon(Icon::Back, page.x + 4.0, rect.y + 16.0, 16.0, page.ui.ink(strength));
    page.ui.text(label, page.x + 18.0, rect.y + 21.0, 14.0, Weight::Medium, strength);
    page.y += 42.0;
    page.ui.clicked(rect)
}

/// The extensions that fit what is looked for in Settings. Gives the one whose
/// page should open.
pub(super) fn found(app: &mut App, page: &mut Page) -> Option<String> {
    let mut open = None;
    for extension in app.extensions.clone() {
        let mut names = vec![extension.name.as_str(), &extension.description, &extension.brings];
        names.extend(extension.settings.iter().map(|field| field.label.as_str()));
        if page.finds(&names) && row(app, page, &extension) {
            open = Some(extension.id);
        }
    }
    open
}

fn all(app: &mut App, page: &mut Page) -> Option<View> {
    let mut next = None;
    page.note(say("Programs and packs that add to the player: ways to practise, sounds, wallpapers, pieces, and whatever else somebody thinks of."));
    match page.buttons(&[(Some(Icon::Plus), say("Add one")), (Some(Icon::Pencil), say("Make one"))]) {
        Some(0) => add(app),
        Some(_) => next = Some(View::Making),
        None => {}
    }
    let all = app.extensions.clone();
    let (theirs, yours): (Vec<Extension>, Vec<Extension>) = all.into_iter().partition(|e| e.source == Source::Shipped);
    for (heading, group) in [(say("Yours"), yours), (say("Comes with the player"), theirs)] {
        if group.is_empty() {
            continue;
        }
        page.heading(heading);
        for extension in group {
            if row(app, page, &extension) {
                next = Some(View::One(extension.id));
            }
        }
        page.y += 8.0;
    }
    next
}

/// the page's own grey with some of an extension's colour in it
pub(super) fn tinted(ground: Color, extension: &Extension, much: f32) -> Color {
    // in the dark it takes more to be seen
    mix(ground, extension.tint(), if theme().is_dark() { much * 1.6 } else { much })
}

/// true if its page should open
fn row(app: &mut App, page: &mut Page, extension: &Extension) -> bool {
    const TALL: f32 = 66.0;
    let (x, y, w) = (page.x, page.y, page.w);
    page.y += TALL;
    let runs = extension.program.is_some();
    let switch = Rect::new(x + w - 48.0, y + 12.0, 48.0, 40.0);
    let ui = &mut *page.ui;
    let row = Rect::new(x - 10.0, y, w + 20.0, TALL - 2.0);
    let hover = ui.hover(row);
    if hover > 0.0 {
        Shape::new(row, 12.0).fill(fade(tinted(theme().panel, extension, 0.08), hover));
    }
    draw_badge(ui, app.badges.of(extension).as_ref(), extension, Rect::new(x, y + 12.0, 40.0, 40.0), 0.35 + 0.65 * hover);
    let left = x + 54.0;
    let room = w - 54.0 - if runs { 62.0 } else { 26.0 };
    ui.text(&ui.fonts.fit(&extension.name, 15.0, Weight::Semi, room), left, y + 28.0, 15.0, Weight::Semi, 1.0);
    let more = match extension.problems.first() {
        Some(problem) => crate::say!("Problem: {problem}", problem = problem),
        None if extension.description.is_empty() => if extension.brings.is_empty() { say("A program that works with the player").into() } else { extension.brings.clone() },
        None => extension.description.clone(),
    };
    ui.text(&ui.fonts.fit(&more, 13.0, Weight::Regular, room), left, y + 47.0, 13.0, Weight::Regular, if extension.problems.is_empty() { SOFT } else { 1.0 });
    if runs {
        let on = app.host.is_running(&extension.id);
        if ui.switch(switch, "", on) {
            flip(app, extension, on);
            return false;
        }
    }
    ui.clicked(row)
}

pub(super) fn flip(app: &mut App, extension: &Extension, on: bool) {
    if on {
        app.turn_off_extension(&extension.id);
    } else {
        app.card = Some(Card::Allow { extension: extension.clone(), then: None });
    }
}

pub fn add(app: &mut App) {
    if let Some(file) = rfd::FileDialog::new().add_filter(say("Extensions"), &["utaext"]).pick_file() {
        cards::take(app, vec![file]);
    }
}

/// how a shortcut is written on this computer
fn pressed(action: &Action) -> Option<String> {
    let keys = if cfg!(target_os = "macos") { say("Shift Cmd") } else { say("Ctrl Shift") };
    action.shortcut().map(|letter| format!("{keys} {letter}"))
}

/// who made it, and which version it is
pub(super) fn made_by(extension: &Extension) -> String {
    let mut words: Vec<String> = Vec::new();
    if !extension.author.is_empty() {
        words.push(crate::say!("By {author}", author = extension.author));
    }
    if !extension.version.is_empty() {
        words.push(if words.is_empty() { crate::say!("Version {version}", version = extension.version) } else { crate::say!("version {version}", version = extension.version) });
    }
    crate::i18n::series(&words)
}

/// everything there is to know about one, and to set
fn about(app: &mut App, page: &mut Page, extension: &Extension) -> Option<View> {
    let went_back = back(page);
    let on = app.host.is_running(&extension.id);

    // ---- what it is ----
    let ui = &mut *page.ui;
    let (x, y, w) = (page.x, page.y, page.w);
    draw_badge(ui, app.badges.of(extension).as_ref(), extension, Rect::new(x, y, 52.0, 52.0), 0.8);
    let room = w - 68.0 - if extension.program.is_some() { 62.0 } else { 0.0 };
    ui.text(&ui.fonts.fit(&extension.name, 20.0, Weight::Semi, room), x + 68.0, y + 23.0, 20.0, Weight::Semi, 1.0);
    ui.text(&ui.fonts.fit(&made_by(extension), 13.0, Weight::Regular, room), x + 68.0, y + 44.0, 13.0, Weight::Regular, SOFT);
    if extension.program.is_some() && ui.switch(Rect::new(x + w - 48.0, y + 6.0, 48.0, 40.0), "", on) {
        flip(app, extension, on);
    }
    page.y += 70.0;
    if !extension.description.is_empty() {
        page.y = page.ui.paragraph(&extension.description, x, page.y - 4.0, w, 14.0, 1.0) + 10.0;
    }
    for problem in &extension.problems {
        page.y = page.ui.paragraph(&crate::say!("Problem: {problem}.", problem = problem), x, page.y - 4.0, w, 14.0, 1.0) + 8.0;
    }
    if !extension.actions.is_empty() {
        page.y += 4.0;
    }
    actions(app, page, extension);
    for part in [settings, brings, may, said, place] {
        part(app, page, extension);
    }
    went_back.then_some(View::All)
}

/// what you can have it do
pub(super) fn actions(app: &mut App, page: &mut Page, extension: &Extension) {
    let (x, w) = (page.x, page.w);
    let piece = if app.screen == Screen::Player { app.song.piece_id.clone() } else { app.library.current_id.clone() };
    for action in &extension.actions {
        let button = if action.button.is_empty() { say("Start") } else { &action.button };
        let ui = &mut *page.ui;
        let bw = ui.button_width(None, button).min(w * 0.45);
        let more = pressed(action).unwrap_or_else(|| if action.is_for_a_piece() { say("With the piece you are in").into() } else { String::new() });
        let line = page.y + if more.is_empty() { 24.0 } else { 16.0 };
        ui.text(&ui.fonts.fit(&action.label, 14.0, Weight::Medium, w - bw - 16.0), x, line, 14.0, Weight::Medium, 1.0);
        ui.text(&more, x, line + 19.0, 13.0, Weight::Regular, SOFT);
        if ui.button(Rect::new(x + w - bw, page.y, bw, 38.0), None, button, Face::Plain) {
            app.act(extension, action, &piece);
        }
        page.y += 50.0;
    }
}

/// how it is set
pub(super) fn settings(app: &mut App, page: &mut Page, extension: &Extension) {
    if extension.settings.is_empty() {
        return;
    }
    page.rule();
    page.heading(say("Settings"));
    for field in &extension.settings {
        let key = crate::extension::kept_as(&extension.id, "", &field.id);
        let now = field.value(app.settings.picked.get(&key));
        let (foot, set) = fields::draw(page.ui, field, &now, &key, (page.x, page.w), page.y);
        page.y = foot;
        if let Some(value) = set {
            app.set_up_extension(extension, &field.id, value);
        }
    }
}

pub(super) fn brings(_: &mut App, page: &mut Page, extension: &Extension) {
    if extension.brings.is_empty() {
        return;
    }
    page.rule();
    page.heading(say("What it brings"));
    page.note(&crate::say!("{brings}.", brings = extension.brings));
    let has = |what: &str| extension.brings.contains(what);
    let place = match (has("wallpaper") || has("colour"), has("sound"), has("piece")) {
        (true, false, false) => say("You find them under Look."),
        (false, true, false) => say("You find them under Sound."),
        (false, false, true) => say("They are offered on Home, under your own pieces."),
        _ => say("Wallpapers and colours are under Look, sounds under Sound, and pieces are offered on Home."),
    };
    page.note(place);
}

/// what it may have the player do
pub(super) fn may(_: &mut App, page: &mut Page, extension: &Extension) {
    let Some(program) = &extension.program else { return };
    let online = program.online.then_some(say("Use the internet"));
    let may: Vec<&str> = program.capabilities.iter().map(|c| c.meaning()).chain(online).collect();
    if may.is_empty() {
        return;
    }
    page.rule();
    page.heading(say("In the player it can"));
    for what in may {
        let lines = page.ui.fonts.wrap(what, 14.0, Weight::Regular, page.w - 18.0);
        disc(page.x + 4.0, page.y + 5.0, 2.5, page.ui.ink(1.0));
        for line in &lines {
            page.ui.text(line, page.x + 18.0, page.y + 10.0, 14.0, Weight::Regular, 1.0);
            page.y += 20.0;
        }
        page.y += 5.0;
    }
    page.y += 4.0;
}

/// what it had to say
pub(super) fn said(app: &mut App, page: &mut Page, extension: &Extension) {
    let log = app.host.log(&extension.id);
    if log.is_empty() {
        return;
    }
    page.rule();
    page.heading(say("What it said"));
    for line in &log[log.len().saturating_sub(LINES)..] {
        let line: String = line.chars().take(400).collect();
        page.y = page.ui.paragraph(&line, page.x, page.y - 6.0, page.w, 13.0, SOFT) + 3.0;
    }
    page.y += 12.0;
    if page.buttons(&[(None, say("Copy all of it"))]).is_some() {
        miniquad::window::clipboard_set(&log.join("\n"));
        app.say(say("Copied"));
    }
}

/// where it is
pub(super) fn place(app: &mut App, page: &mut Page, extension: &Extension) {
    page.rule();
    page.y += 4.0;
    let mut buttons = vec![(Some(Icon::Folder), say("Show its folder"))];
    match extension.source {
        Source::Shipped => {}
        Source::Added => buttons.push((Some(Icon::Bin), say("Remove"))),
        Source::Folder => buttons.extend([(Some(Icon::Outward), say("Pack it")), (Some(Icon::Close), say("Stop using it"))]),
    }
    match page.buttons(&buttons) {
        Some(0) => show(app, &extension.folder),
        Some(1) if extension.source == Source::Folder => pack(app, extension),
        Some(_) if extension.source == Source::Folder => app.remove_extension(extension),
        Some(_) => app.card = Some(Card::RemoveExtension(extension.clone())),
        None => {}
    }
    if extension.source == Source::Folder {
        page.note(say("It runs from the folder you are writing it in, and starts again whenever you save. Pack it to pass it on as one .utaext file."));
    }
}

/// for whoever wants to write one
pub(super) fn making(app: &mut App, page: &mut Page) -> Option<View> {
    let (x, w) = (page.x, page.w);
    page.ui.text(say("Make an extension"), x, page.y + 18.0, 20.0, Weight::Semi, 1.0);
    page.y += 36.0;
    let words = say("An extension is a folder with a short text file that says what it is, and a program in any language that reads a line and writes a line. It can follow the music and your playing, show panels, write on the notes, play sounds, set up practice, bring pieces, sounds and wallpapers, and make films.");
    page.y = page.ui.paragraph(words, x, page.y - 4.0, w, 14.0, 1.0) + 16.0;

    let mut next = None;
    let steps = [
        (say("Start with one that works"), say("Choose a name and a place. You get a folder with a small extension in Python that already does something, and the guide."), say("New extension")),
        (say("Or use a folder you have"), say("The player runs it from there and starts it again whenever you save a file in it."), say("Choose a folder")),
        (say("Pass it on"), say("The page of your extension has a button that packs it into one .utaext file. Whoever drops that on the player has it too."), ""),
    ];
    for (i, (what, how, button)) in steps.into_iter().enumerate() {
        page.rule();
        page.ui.text(what, x, page.y + 16.0, 15.0, Weight::Semi, 1.0);
        page.y = page.ui.paragraph(how, x, page.y + 22.0, w, 14.0, SOFT) + 8.0;
        if button.is_empty() || page.buttons(&[(Some(if i == 0 { Icon::Plus } else { Icon::Folder }), button)]).is_none() {
            continue;
        }
        let known: Vec<_> = app.settings.extension_folders.clone();
        if i == 0 {
            if let Some(folder) = rfd::FileDialog::new().set_file_name(say("My extension")).set_title(say("Where should it go?")).save_file() {
                app.make_extension(&folder);
            }
        } else if let Some(folder) = rfd::FileDialog::new().pick_folder() {
            app.use_folder(&folder);
        }
        // the page of the new one, once it is there
        if let Some(new) = app.settings.extension_folders.first().filter(|f| known.first() != Some(f)) {
            next = app.extensions.iter().find(|e| e.folder == *new).map(|e| View::One(e.id.clone()));
        }
    }
    next
}

/// one file to pass on, wherever you want it
fn pack(app: &mut App, extension: &Extension) {
    let name = format!("{}.utaext", extension.id);
    let Some(to) = rfd::FileDialog::new().set_file_name(name).set_title(say("Where should it go?")).save_file() else { return };
    match crate::utaext::pack(&extension.folder, &to) {
        Ok(()) => app.say(crate::say!("{name} is packed", name = extension.name)),
        Err(why) => app.say(crate::say!("{name} couldn't be packed: {why}", name = extension.name, why = why)),
    }
}

/// open a folder in the Finder, or what this computer has instead
pub fn show(app: &mut App, folder: &std::path::Path) {
    if !open_outside(folder.as_os_str()) {
        app.say(crate::say!("It is in {folder}", folder = folder.display()));
    }
}

/// open a page in the browser
pub fn visit(app: &mut App, page: &str) {
    if !open_outside(page.as_ref()) {
        app.say(crate::say!("It is at {page}", page = page));
    }
}

fn open_outside(what: &std::ffi::OsStr) -> bool {
    let opener = if cfg!(target_os = "macos") { "open" } else if cfg!(target_os = "windows") { "explorer" } else { "xdg-open" };
    std::process::Command::new(opener).arg(what).spawn().is_ok()
}
