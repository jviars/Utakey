//! Cards: what is laid over the whole window until you have answered it. They
//! look and work the same on Home and in the player.

use std::path::PathBuf;

use macroquad::prelude::*;
use serde_json::Value;

use crate::app::incoming::{is_music, kind_of, music_in, of_no_use, Arrived, FileKind};
use crate::i18n::say;
use crate::app::{file_name, in_a_row, App, Screen};
use crate::exercises::{Exercise, Family};
use crate::extension::{is_extension, Action, Extension, Source};
use crate::fields::{self, Kind};
use crate::keys;
use crate::labels::LabelKind;
use crate::landing::reached;
use crate::level;
use crate::menu::choose_music;
use crate::practice::HandChoice;
use crate::library::{describe_last_played, fmt_hours_minutes, Attempt, PieceEntry};
use crate::render::gfx::{disc, fill, mix, stroke, Shape};
use crate::render::palette::SOFT;
use crate::recordings::Takes;
use crate::render::words::Weight;
use crate::render::theme::theme;
use crate::ui::{draw_icon, Face, Icon, Ui};

/// above everything else that floats
const LAYER: u8 = 9;

pub enum Card {
    /// before someone else's program runs for the first time; `then` is what
    /// you were about to have it do
    Allow { extension: Extension, then: Option<Wish> },
    /// the choices that come with an action
    Act { extension: Extension, wish: Wish, chosen: Vec<Value> },
    RemoveExtension(Extension),
    /// a piece by its id, and what its names are being changed to
    Rename { piece: String, title: String, composer: String },
    /// a song in the Studio
    NameSong { song: String, title: String },
    RemovePiece(String),
    /// how a piece is coming along
    Progress(String),
    /// what you recorded of a piece
    Takes(Takes),
    /// a place to drop a song
    NewSong,
    /// a scale or an arpeggio to choose
    Exercise(Exercise),
    /// a backup, before it takes the place of everything
    Restore(PathBuf),
}

/// an action, and what it is to be done with
pub struct Wish {
    pub action: Action,
    /// by its id
    pub piece: String,
    /// for an action that takes files
    pub files: Vec<PathBuf>,
}

impl Card {
    pub fn takes(piece: &str) -> Card {
        Card::Takes(Takes::of(piece))
    }
}

/// is something in front of everything?
pub fn showing(app: &App) -> bool {
    app.card.is_some() || app.shoot.is_some()
}

/// Is it asking whether a program may run, or go? Only you can answer that,
/// never an extension on your behalf.
pub fn asks_you(app: &App) -> bool {
    matches!(app.card, Some(Card::Allow { .. } | Card::RemoveExtension(_) | Card::Restore(_)))
}

/// which of them it is, 0 for none
pub fn which(app: &App) -> u8 {
    match &app.card {
        _ if app.shoot.is_some() => 1,
        None => 0,
        Some(Card::Allow { .. }) => 2,
        Some(Card::Act { .. }) => 3,
        Some(Card::RemoveExtension(_)) => 4,
        Some(Card::Rename { .. }) => 5,
        Some(Card::RemovePiece(_)) => 6,
        Some(Card::Progress(_)) => 7,
        Some(Card::Takes(_)) => 8,
        Some(Card::NewSong) => 9,
        Some(Card::NameSong { .. }) => 10,
        Some(Card::Restore(_)) => 11,
        Some(Card::Exercise(_)) => 12,
    }
}

/// Files you chose or dropped, whatever they are. On Home music goes into the
/// library, over a piece it opens. A sound, a wallpaper or an extension is added
/// and shown where it belongs. What only an extension has a use for comes on
/// its card.
pub fn take(app: &mut App, files: Vec<PathBuf>) {
    let opens = app.screen == Screen::Player;
    take_in(app, files, opens);
}

/// the same, but music opens wherever you are
pub fn open(app: &mut App, files: Vec<PathBuf>) {
    take_in(app, files, true);
}

fn take_in(app: &mut App, files: Vec<PathBuf>, opens: bool) {
    // a folder is all the music in it, but for one with an extension in it
    let (folders, mut files): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| f.is_dir() && !is_extension(f));
    let inside: Vec<PathBuf> = folders.iter().flat_map(|f| music_in(f)).collect();
    // what could not be used is said last, or good news would cover it up
    let mut refused = (inside.is_empty() && !folders.is_empty()).then(|| crate::say!("There is no music in “{folder}”", folder = file_name(&folders[0])));
    // many are added quietly, one after the other
    if !inside.is_empty() || files.iter().filter(|f| is_music(f)).count() > 1 {
        let (music, others): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| is_music(f));
        app.bring_in(inside.into_iter().chain(music).collect());
        files = others;
    }
    let mut arrived = None;
    for file in files {
        let done = match kind_of(&file) {
            Some(FileKind::Music) => app.add_music(&file, opens),
            Some(FileKind::Sound) => app.add_sound(&file).map(|()| arrived = Some(Arrived::Sound)),
            Some(FileKind::Picture) => app.choose_picture(&file).map(|()| arrived = Some(Arrived::Picture)),
            Some(FileKind::Extension) => app.add_extension(&file).map(|id| {
                // several are shown as a list
                let first = !matches!(arrived, Some(Arrived::Extension(_)));
                arrived = Some(Arrived::Extension(first.then_some(id)));
            }),
            Some(FileKind::Backup) => {
                app.card = Some(Card::Restore(file));
                Ok(())
            }
            None => match app.taker(&file) {
                Some((extension, action)) => {
                    app.hand_over(&extension, &action, file);
                    Ok(())
                }
                // it may be music under a name that doesn't say so
                None if could_be_music(&file) => app.add_music(&file, opens).map_err(|_| of_no_use(&file)),
                None => Err(of_no_use(&file)),
            },
        };
        refused = done.err().or(refused);
    }
    if let Some(why) = refused {
        app.refuse(why);
    }
    app.arrived = arrived.or(app.arrived.take());
}

/// nobody writes music as long as a film
fn could_be_music(file: &std::path::Path) -> bool {
    const LONGEST: u64 = 16 * 1024 * 1024;
    std::fs::metadata(file).is_ok_and(|about| about.len() <= LONGEST)
}

/// before anything answers the mouse
pub fn announce(app: &App, ui: &mut Ui, sw: f32, sh: f32) {
    if showing(app) {
        ui.cover(LAYER, Rect::new(0.0, 0.0, sw, sh));
    }
}

pub fn update_and_draw(app: &mut App, ui: &mut Ui, sw: f32, sh: f32) {
    if !showing(app) {
        return;
    }
    ui.on_layer(LAYER);
    ui.dim(sw, sh);
    let place = Place { sw, sh };
    if app.shoot.is_some() {
        filming(app, ui, place);
    } else if let Some(card) = app.card.take() {
        // Escape is the same as saying no
        let left = !ui.typing() && keys::pressed(KeyCode::Escape);
        if let Some(card) = draw(app, ui, place, card).filter(|_| !left) {
            app.card = Some(card);
        }
    }
    ui.on_layer(0);
}

#[derive(Clone, Copy)]
struct Place {
    sw: f32,
    sh: f32,
}

impl Place {
    /// room for a card this wide, inside its edges
    fn inner(self, w: f32) -> f32 {
        w.min(self.sw - 32.0) - 64.0
    }

    /// the card itself, in the middle; returns where its contents begin
    fn card(self, ui: &mut Ui, inner: f32, h: f32) -> (Rect, f32) {
        let w = inner + 64.0;
        let card = Rect::new(((self.sw - w) / 2.0).round(), ((self.sh - h) / 2.0).max(8.0).round() + ui.rise, w, h.round());
        ui.sheet(card, 20.0);
        (card, card.x + 32.0)
    }
}

/// how tall a paragraph will be
fn tall(ui: &Ui, text: &str, size: f32, room: f32) -> f32 {
    ui.fonts.wrap(text, size, Weight::Regular, room).len() as f32 * crate::i18n::line_step(size) + size * 0.3
}

/// two buttons along the foot of a card: `Some(true)` for the second
fn answer(ui: &mut Ui, card: Rect, no: &str, yes: &str) -> Option<bool> {
    let half = (card.w - 64.0 - 10.0) / 2.0;
    let (x, y) = (card.x + 32.0, card.y + card.h - 72.0);
    if ui.button(Rect::new(x, y, half, 40.0), None, no, Face::Plain) {
        Some(false)
    } else if ui.button(Rect::new(x + half + 10.0, y, half, 40.0), None, yes, Face::Primary) {
        Some(true)
    } else {
        None
    }
}

/// gives the card back if it stays
fn draw(app: &mut App, ui: &mut Ui, place: Place, card: Card) -> Option<Card> {
    match card {
        Card::Allow { extension, then } => match allow(ui, place, &extension, app.wants_more(&extension) && app.settings.agreed.contains_key(&extension.id)) {
            None => Some(Card::Allow { extension, then }),
            Some(yes) => {
                if yes {
                    app.allow_extension(&extension);
                }
                if let Some(wish) = then.filter(|_| yes && app.host.is_running(&extension.id)) {
                    app.wish(&extension, wish);
                }
                // which may have put up a card of its own
                app.card.take()
            }
        },
        Card::Act { extension, mut wish, mut chosen } => {
            let title = app.library.piece(&wish.piece).filter(|_| wish.action.is_for_a_piece()).map(|p| p.display_title().to_string()).unwrap_or_default();
            match act(ui, place, &mut wish, &mut chosen, &title) {
                None => Some(Card::Act { extension, wish, chosen }),
                Some(yes) => {
                    if yes {
                        app.perform(&extension, &wish, &chosen);
                    }
                    None
                }
            }
        }
        Card::RemoveExtension(extension) => {
            let words = say("Its files are deleted from this app. A file you added it from stays where it is, and so does what it wrote down for you, in case you add it again.");
            match question(ui, place, &crate::say!("Remove {extension}?", extension = extension.name), words, say("Keep it"), say("Remove")) {
                None => Some(Card::RemoveExtension(extension)),
                Some(yes) => {
                    if yes {
                        app.remove_extension(&extension);
                    }
                    None
                }
            }
        }
        Card::RemovePiece(piece) => {
            let entry = app.library.piece(&piece)?;
            let words = say("Its grades, bookmarks and practice time go with it, and so does the app's own copy. A file you added it from stays where it is.");
            match question(ui, place, &crate::say!("Remove “{title}”?", title = entry.display_title()), words, say("Keep it"), say("Remove")) {
                None => Some(Card::RemovePiece(piece)),
                Some(yes) => {
                    if yes {
                        app.remove_piece(&piece);
                    }
                    None
                }
            }
        }
        Card::Restore(file) => {
            let words = say("Your pieces, songs, recordings, grades and settings here give way to those in the backup. What is here now is backed up first, into the folder “backups” among the app's files.");
            match question(ui, place, &crate::say!("Restore “{file}”?", file = file_name(&file)), words, say("Leave it"), say("Restore")) {
                None => Some(Card::Restore(file)),
                Some(yes) => {
                    if yes {
                        app.or_say(|app| app.restore(&file));
                    }
                    None
                }
            }
        }
        Card::Progress(piece) => {
            let done = progress(ui, place, app.library.piece(&piece)?);
            (!done).then_some(Card::Progress(piece))
        }
        Card::Takes(mut takes) => {
            let inner = place.inner(520.0);
            let (card, _) = place.card(ui, inner, takes.height(place.sh));
            let done = takes.draw(app, ui, card);
            (!done).then_some(Card::Takes(takes))
        }
        Card::NewSong => match new_song(ui, place, &app.kinds_of_music()) {
            None => Some(Card::NewSong),
            Some(chosen) => {
                if chosen {
                    let files = choose_music(app);
                    take(app, files);
                }
                // which may have put up a card of its own
                app.card.take()
            }
        },
        Card::Exercise(mut exercise) => match choose_exercise(app, ui, place, &mut exercise) {
            None => Some(Card::Exercise(exercise)),
            Some(yes) => {
                if yes {
                    app.play_exercise(exercise);
                }
                app.card.take()
            }
        },
        Card::NameSong { song, mut title } => match rename(ui, place, &mut [("rename-title", say("Title"), &mut title)]) {
            None => Some(Card::NameSong { song, title }),
            Some(yes) => {
                if yes {
                    app.rename_song(&song, &title);
                }
                ui.stop_typing();
                None
            }
        },
        Card::Rename { piece, mut title, mut composer } => match rename(ui, place, &mut [("rename-title", say("Title"), &mut title), ("rename-composer", say("Composer"), &mut composer)]) {
            None => Some(Card::Rename { piece, title, composer }),
            Some(yes) => {
                if yes {
                    app.rename_piece(&piece, &title, &composer);
                }
                ui.stop_typing();
                None
            }
        },
    }
}

/// true to choose a file, false to leave it; dropping one anywhere on the
/// window does as well
fn new_song(ui: &mut Ui, place: Place, kinds: &str) -> Option<bool> {
    let inner = place.inner(500.0);
    let (card, x) = place.card(ui, inner, 330.0);
    ui.text(say("New song"), x, card.y + 46.0, 20.0, Weight::Semi, 1.0);
    let away = ui.icon(card.x + card.w - 36.0, card.y + 39.0, Icon::Close);
    let drop = Rect::new(x, card.y + 74.0, inner, 224.0);
    drop_zone(ui, drop);
    let (cx, y) = (drop.x + drop.w / 2.0, drop.y);
    draw_icon(Icon::Fetch, cx, y + 50.0, 30.0, ui.ink(1.0));
    ui.centred(&crate::say!("Drop a {kinds} file here", kinds = kinds), cx, y + 94.0, 15.0, Weight::Medium, 1.0);
    ui.centred(say("It goes into your library, with sheet music and falling notes."), cx, y + 118.0, 13.0, Weight::Regular, SOFT);
    let w = ui.button_width(None, say("Choose a file"));
    let choose = ui.button(Rect::new(cx - w / 2.0, y + 152.0, w, 40.0), None, say("Choose a file"), Face::Primary) || ui.clicked(drop);
    if choose { Some(true) } else { away.then_some(false) }
}

/// Which scale, in which key, how far and with which hands. The fingers of each
/// hand show beneath, for what is chosen.
fn choose_exercise(app: &mut App, ui: &mut Ui, place: Place, exercise: &mut Exercise) -> Option<bool> {
    let inner = place.inner(600.0);
    // closer together where the window is low
    let row = ((place.sh - 16.0 - 68.0 - 200.0) / 4.0).clamp(66.0, 78.0);
    let (card, x) = place.card(ui, inner, 68.0 + 4.0 * row + 200.0);
    ui.text(say("Scales and exercises"), x, card.y + 50.0, 20.0, Weight::Semi, 1.0);
    let mut y = card.y + 68.0;
    let half = (inner - 16.0) / 2.0;
    let mut pick = |label: &str, x: f32, y: f32, w: f32, names: &[&str], now: usize| {
        ui.text(label, x, y + 16.0, 14.0, Weight::Semi, 1.0);
        ui.segments(Rect::new(x, y + 26.0, w, 38.0), names, now)
    };
    let family = exercise.kind.family();
    let at = Family::ALL.iter().position(|f| *f == family).unwrap_or(0);
    if let Some(i) = pick(say("What"), x, y, inner, &Family::ALL.map(Family::name), at) {
        exercise.kind = exercise.kind.within(Family::ALL[i]);
    }
    y += row;
    let kinds = exercise.kind.family().kinds();
    let at = kinds.iter().position(|k| *k == exercise.kind).unwrap_or(0);
    if let Some(i) = pick(say("Which"), x, y, inner, &kinds.iter().map(|k| k.name()).collect::<Vec<_>>(), at) {
        exercise.kind = kinds[i];
    }
    y += row;
    let roots = Exercise::roots(exercise.kind);
    let root_names = if crate::i18n::current() == crate::i18n::Language::Japanese { roots.map(crate::labels::japanese_written_name) } else { roots.map(str::to_string) };
    let root_names = root_names.iter().map(String::as_str).collect::<Vec<_>>();
    if let Some(i) = pick(say("Key"), x, y, inner, &root_names, exercise.root) {
        exercise.root = i;
    }
    y += row;
    let hands = [(HandChoice::Both, say("Both")), (HandChoice::Left, say("Left")), (HandChoice::Right, say("Right"))];
    let at = hands.iter().position(|(hand, _)| *hand == exercise.hands).unwrap_or(0);
    let stretches = exercise.kind.family() != Family::Five;
    if let Some(i) = pick(say("Hands"), x, y, if stretches { half } else { inner }, &hands.map(|(_, name)| name), at) {
        exercise.hands = hands[i].0;
    }
    if stretches {
        if let Some(i) = pick(say("Octaves"), x + half + 16.0, y, half, &["1", "2", "3", "4"], exercise.octaves as usize - 1) {
            exercise.octaves = i as u8 + 1;
        }
    }
    y += row + 4.0;
    for (name, right, other) in [(say("Right hand"), true, HandChoice::Left), (say("Left hand"), false, HandChoice::Right)] {
        let steps = exercise.steps(right);
        let up: Vec<String> = steps[..=steps.len() / 2].iter().map(|s| s.finger.to_string()).collect();
        let strength = if exercise.hands == other { 0.3 } else { 1.0 };
        ui.text(name, x, y + 12.0, 13.0, Weight::Regular, SOFT * strength);
        // evenly, and closer together the more there are
        let each = ((inner - 92.0) / up.len() as f32).min(22.0);
        for (i, finger) in up.iter().enumerate() {
            ui.centred(finger, x + 92.0 + each * (i as f32 + 0.5), y + 7.5, 13.0, Weight::Medium, strength);
        }
        y += 22.0;
    }
    let shown = app.settings.note_labels == LabelKind::FingerHints;
    if ui.switch(Rect::new(x, y + 8.0, inner, 38.0), say("Write the fingers on the notes"), shown) {
        app.settings.note_labels = if shown { LabelKind::None } else { LabelKind::FingerHints };
        app.look_changed();
    }
    answer(ui, card, say("Cancel"), say("Play it"))
}

/// the ground of a place to drop files on
fn drop_zone(ui: &mut Ui, rect: Rect) {
    let hover = ui.hover(rect);
    Shape::new(rect, 16.0).fill(mix(theme().side, theme().panel, hover));
    dashed(rect, 16.0, mix(theme().idle, theme().ink, hover * 0.5));
}

/// a line of dashes just inside a rounded box
fn dashed(rect: Rect, radius: f32, color: Color) {
    let (l, t, r, b) = (rect.x + 0.75, rect.y + 0.75, rect.x + rect.w - 0.75, rect.y + rect.h - 0.75);
    let corner = |cx: f32, cy: f32, from: f32| (0..=8).map(move |i| vec2(cx, cy) + Vec2::from_angle((from + i as f32 * 11.25).to_radians()) * radius);
    let around: Vec<Vec2> = corner(l + radius, t + radius, 180.0).chain(corner(r - radius, t + radius, 270.0)).chain(corner(r - radius, b - radius, 0.0)).chain(corner(l + radius, b - radius, 90.0)).chain([vec2(l, t + radius)]).collect();
    let whole: f32 = around.windows(2).map(|p| p[0].distance(p[1])).sum();
    // as many as fit, so that the last meets the first like any other
    let step = whole / (whole / 11.0).round();
    let (mut dash, mut along) = (vec![around[0]], 0.0);
    for pair in around.windows(2) {
        let (mut at, long) = (0.0, pair[0].distance(pair[1]));
        while at < long {
            let within = along % step;
            let drawn = within < step * 0.55;
            let left = if drawn { step * 0.55 - within } else { step - within };
            let go = left.min(long - at).max(0.01);
            (at, along) = (at + go, along + go);
            let point = pair[0].lerp(pair[1], (at / long).min(1.0));
            if drawn {
                dash.push(point);
            }
            if go >= left - 0.001 {
                if drawn {
                    stroke(&dash, false, 1.5, color);
                }
                dash = vec![point];
            }
        }
    }
}

fn question(ui: &mut Ui, place: Place, title: &str, words: &str, no: &str, yes: &str) -> Option<bool> {
    let inner = place.inner(460.0);
    let (card, x) = place.card(ui, inner, 66.0 + tall(ui, words, 14.0, inner) + 98.0);
    ui.text(&ui.fonts.fit(title, 20.0, Weight::Semi, inner), x, card.y + 50.0, 20.0, Weight::Semi, 1.0);
    ui.paragraph(words, x, card.y + 66.0, inner, 14.0, SOFT);
    answer(ui, card, no, yes)
}

/// `again`: you did before, but it can do more now
fn allow(ui: &mut Ui, place: Place, extension: &Extension, again: bool) -> Option<bool> {
    let mut may: Vec<&str> = Vec::new();
    if let Some(program) = &extension.program {
        may.extend(program.capabilities.iter().map(|c| c.meaning()));
        may.extend(program.online.then_some(say("Use the internet")));
    }
    let warning = match extension.source {
        _ if again => say("It has been updated and can do more now than when you turned it on, so it asks again."),
        Source::Shipped => say("It comes with the player and runs beside it as a program of its own. You can turn it off again at any time."),
        _ => say("It runs its own program on this computer, able to do anything an app you open can do. Turn it on only if you trust where it came from."),
    };
    let inner = place.inner(460.0);
    // closer together where the window is low
    let rest = 66.0 + tall(ui, warning, 14.0, inner) + 8.0 + 34.0 + 98.0;
    let line = ((place.sh - 16.0 - rest) / may.len().max(1) as f32).clamp(20.0, 28.0);
    let (card, x) = place.card(ui, inner, if may.is_empty() { rest - 34.0 } else { rest + may.len() as f32 * line });
    let title = ui.fonts.fit(&crate::say!("Turn on {extension}?", extension = extension.name), 20.0, Weight::Semi, inner);
    ui.text(&title, x, card.y + 50.0, 20.0, Weight::Semi, 1.0);
    let mut y = ui.paragraph(warning, x, card.y + 66.0, inner, 14.0, SOFT) + 14.0;
    if !may.is_empty() {
        ui.text(say("In the player it can"), x, y + 14.0, 14.0, Weight::Semi, 1.0);
        y += 28.0;
        for what in may {
            disc(x + 4.0, y + 10.0, 2.5, ui.ink(1.0));
            ui.text(what, x + 18.0, y + 15.0, 14.0, Weight::Regular, 1.0);
            y += line;
        }
    }
    answer(ui, card, say("Not now"), say("Turn it on"))
}

/// An integration's own card: a name, a sentence, the files it is done with
/// and rows to choose from.
fn act(ui: &mut Ui, place: Place, wish: &mut Wish, chosen: &mut [Value], piece: &str) -> Option<bool> {
    let inner = place.inner(520.0);
    let action = &wish.action;
    let named = if piece.is_empty() { 0.0 } else { 26.0 };
    let hint = if action.hint.is_empty() { 0.0 } else { tall(ui, &action.hint, 14.0, inner) + 4.0 };
    let files = if action.takes.is_empty() { 0.0 } else { files_height(wish.files.len()) };
    let above = 68.0 + named + hint + files;
    // Plain choices keep their even rows, closer together in a low window so
    // that the buttons fit; anything else is as tall as it is
    let even = action.choices.iter().all(|c| c.kind == Kind::Options && c.options.len() <= 4 && c.hint.is_empty());
    let count = action.choices.len() as f32;
    let row = ((place.sh - 16.0 - above - 92.0) / count.max(1.0)).clamp(66.0, 80.0);
    let rows: f32 = if even { count * row + 92.0 } else { action.choices.iter().map(|c| fields::height(ui, c, inner)).sum::<f32>() + 96.0 };
    let (card, x) = place.card(ui, inner, if even { above + rows } else { (above + rows).min(place.sh - 16.0) });
    ui.text(&ui.fonts.fit(&action.label, 20.0, Weight::Semi, inner), x, card.y + 50.0, 20.0, Weight::Semi, 1.0);
    let mut y = card.y + 68.0;
    if named > 0.0 {
        ui.text(&ui.fonts.fit(piece, 14.0, Weight::Regular, inner), x, y + 8.0, 14.0, Weight::Regular, SOFT);
        y += named;
    }
    if hint > 0.0 {
        ui.paragraph(&action.hint, x, y - 4.0, inner, 14.0, SOFT);
        y += hint;
    }
    let mut choose = files > 0.0 && the_files(ui, &action.takes, &mut wish.files, x, y, inner);
    y += files;
    for (choice, chosen) in action.choices.iter().zip(chosen) {
        if even {
            ui.text(&choice.label, x, y + 16.0, 14.0, Weight::Semi, 1.0);
            let options: Vec<&str> = choice.options.iter().map(String::as_str).collect();
            let current = choice.options.iter().position(|o| Some(o.as_str()) == chosen.as_str()).unwrap_or(0);
            if let Some(i) = ui.segments(Rect::new(x, y + 26.0, inner, 38.0), &options, current) {
                *chosen = Value::String(choice.options[i].clone());
            }
            y += row;
            continue;
        }
        let (foot, set) = fields::draw(ui, choice, chosen, &format!("act/{}/{}", action.id, choice.id), (x, inner), y);
        y = foot;
        if let Some(set) = set {
            *chosen = set;
        }
    }
    // there is nothing to start without a file
    let without = files > 0.0 && wish.files.is_empty();
    let go = if without { say("Choose a file") } else if action.button.is_empty() { say("Start") } else { &action.button };
    let mut said = answer(ui, card, say("Cancel"), go);
    if without && said == Some(true) {
        (choose, said) = (true, None);
    }
    if choose {
        let ends: Vec<&str> = action.takes.iter().map(String::as_str).collect();
        wish.files = rfd::FileDialog::new().add_filter(kinds(&action.takes), &ends).pick_files().unwrap_or_default();
    }
    said
}

/// how many files of a card have a line of their own
const LINES: usize = 3;

fn files_height(count: usize) -> f32 {
    match count {
        0 => 138.0 + 18.0,
        n => n.min(LINES) as f32 * 54.0 + if n > LINES { 26.0 } else { 0.0 } + 10.0,
    }
}

/// a place to drop files, or the ones that are there; true to choose one
fn the_files(ui: &mut Ui, takes: &[String], files: &mut Vec<PathBuf>, x: f32, y: f32, w: f32) -> bool {
    if files.is_empty() {
        let drop = Rect::new(x, y, w, 138.0);
        drop_zone(ui, drop);
        let cx = x + w / 2.0;
        draw_icon(Icon::Fetch, cx, y + 42.0, 26.0, ui.ink(1.0));
        ui.centred(say("Drop a file here"), cx, y + 82.0, 15.0, Weight::Medium, 1.0);
        ui.centred(&kinds(takes), cx, y + 105.0, 13.0, Weight::Regular, SOFT);
        return ui.clicked(drop);
    }
    let mut gone = None;
    for (i, file) in files.iter().take(LINES).enumerate() {
        let line = Rect::new(x, y + i as f32 * 54.0, w, 46.0);
        Shape::new(line, 12.0).fill(theme().side);
        let cy = line.y + line.h / 2.0;
        draw_icon(Icon::Note, x + 22.0, cy, 17.0, ui.ink(1.0));
        let name = ui.fonts.fit(&file_name(file), 14.0, Weight::Medium, w - 90.0);
        ui.text(&name, x + 42.0, cy + 5.0, 14.0, Weight::Medium, 1.0);
        if ui.icon(x + w - 24.0, cy, Icon::Close) {
            gone = Some(i);
        }
    }
    if files.len() > LINES {
        ui.text(&crate::say!("and {n} more", n = files.len() - LINES), x, y + LINES as f32 * 54.0 + 12.0, 13.0, Weight::Regular, SOFT);
    }
    if let Some(i) = gone {
        files.remove(i);
    }
    false
}

/// "MP3, WAV or FLAC"
fn kinds(takes: &[String]) -> String {
    in_a_row(&takes.iter().map(|t| t.to_uppercase()).collect::<Vec<_>>())
}

fn rename(ui: &mut Ui, place: Place, fields: &mut [(&str, &str, &mut String)]) -> Option<bool> {
    let inner = place.inner(460.0);
    let (card, x) = place.card(ui, inner, 152.0 + 80.0 * fields.len() as f32);
    ui.text(say("Rename"), x, card.y + 50.0, 20.0, Weight::Semi, 1.0);
    // Enter says yes, but not on the frame it only finished a field
    let enter = keys::pressed(KeyCode::Enter);
    let mut y = card.y + 72.0;
    for (id, label, value) in fields {
        ui.text(label, x, y + 14.0, 14.0, Weight::Semi, 1.0);
        ui.text_field(id, Rect::new(x, y + 24.0, inner, 42.0), value, "", None);
        y += 80.0;
    }
    if enter { Some(true) } else { answer(ui, card, say("Cancel"), say("Save")) }
}

/// The best grade, the time put in and how far you have got, then every graded
/// pass in a row. True once you are done looking.
/// what you have managed in it so far, in a line. Empty before there is any
fn feats(piece: &PieceEntry) -> String {
    let mut told = Vec::new();
    if piece.finishes > 0 {
        told.push(crate::say!("Played whole {n} times", n = piece.finishes));
    }
    told.extend(piece.fastest.map(|speed| crate::say!("Clean at {speed} speed", speed = percent(speed))));
    if piece.longest_run > 1 {
        told.push(crate::say!("{n} notes in a row", n = piece.longest_run));
    }
    told.join("  ·  ")
}

fn progress(ui: &mut Ui, place: Place, piece: &PieceEntry) -> bool {
    const PLOT: f32 = 140.0;
    let inner = place.inner(600.0);
    let none = piece.attempts.is_empty();
    let feats = feats(piece);
    let more = if feats.is_empty() { 0.0 } else { 30.0 };
    let (card, x) = place.card(ui, inner, more + if none { 386.0 } else { 520.0 });
    ui.text(say("Progress"), x, card.y + 50.0, 20.0, Weight::Semi, 1.0);
    let about = piece.level.map_or(piece.display_title().to_string(), |hard| crate::say!("{title}, {level}", title = piece.display_title(), level = level::word(hard).to_lowercase()));
    ui.text(&ui.fonts.fit(&about, 14.0, Weight::Regular, inner), x, card.y + 72.0, 14.0, Weight::Regular, SOFT);
    ui.text_right(&describe_last_played(piece.last_played, miniquad::date::now()), x + inner, card.y + 48.0, 13.0, Weight::Regular, SOFT);

    let (bar, share) = reached(piece);
    let (minutes, days) = piece.practised();
    let figures = [
        (say("Best grade"), piece.best().map_or(say("None yet").into(), |a| a.grade.clone()), piece.best().map_or(String::new(), |a| crate::say!("{share} right", share = percent(a.accuracy)))),
        (say("Practice time"), fmt_hours_minutes(minutes), match days {
            // earlier versions only counted all the pieces together
            0 => say("Counted from now on").into(),
            _ if minutes < 0.5 => say("Less than a minute so far").into(),
            1 => say("On 1 day").into(),
            n => crate::say!("On {n} days", n = n),
        }),
        (say("Reached"), percent(share), bar),
    ];
    let y = card.y + 118.0;
    let column = inner / 3.0;
    for (i, (label, value, more)) in figures.iter().enumerate() {
        let x = x + i as f32 * column;
        ui.text(label, x, y, 13.0, Weight::Regular, SOFT);
        ui.text(&ui.fonts.fit(value, 26.0, Weight::Semi, column - 12.0), x, y + 36.0, 26.0, Weight::Semi, 1.0);
        ui.text(&ui.fonts.fit(more, 13.0, Weight::Regular, column - 12.0), x, y + 60.0, 13.0, Weight::Regular, SOFT);
    }

    if more > 0.0 {
        ui.text(&ui.fonts.fit(&feats, 14.0, Weight::Regular, inner), x, y + 91.0, 14.0, Weight::Regular, 1.0);
    }
    let y = y + 104.0 + more;
    ui.text(say("Notes you got right"), x, y, 14.0, Weight::Semi, 1.0);
    let plot = Rect::new(x + 48.0, y + 24.0, inner - 58.0, PLOT);
    if none {
        let words = say("Play it to the end in Melody, Rhythm or Recital, and the result shows here. The next one goes beside it.");
        ui.paragraph(words, x, y + 12.0, inner, 14.0, SOFT);
    } else {
        passes(ui, plot, &piece.attempts, (x + inner, y));
    }
    ui.button(Rect::new(x, card.y + card.h - 72.0, inner, 40.0), None, say("Done"), Face::Primary)
}

/// every graded pass, oldest first, each as far from the next. The words beside
/// the heading are about the latest one, or the one under the mouse.
fn passes(ui: &mut Ui, plot: Rect, passes: &[Attempt], words_at: (f32, f32)) {
    for share in [0.0, 0.5, 1.0] {
        let y = plot.y + plot.h * (1.0 - share);
        draw_rectangle(plot.x, y.round(), plot.w, 1.0, theme().line);
        ui.text_right(&percent(share), plot.x - 10.0, y + 5.0, 13.0, Weight::Regular, SOFT);
    }
    let last = passes.len() - 1;
    // a dot keeps clear of either end; a single one stands in the middle
    let (from, wide) = (plot.x + 8.0, plot.w - 16.0);
    let at = |i: usize| {
        let along = if last == 0 { 0.5 } else { i as f32 / last as f32 };
        vec2(from + wide * along, plot.y + plot.h * (1.0 - passes[i].accuracy.clamp(0.0, 1.0)))
    };
    let around = Rect::new(plot.x - 6.0, plot.y - 14.0, plot.w + 12.0, plot.h + 28.0);
    let pointed = ui.hovering(around).then(|| ((ui.mouse.x - from) / wide * last as f32).round().clamp(0.0, last as f32) as usize);

    if let Some(i) = pointed {
        draw_rectangle(at(i).x.round(), plot.y, 1.0, plot.h, theme().idle);
    }
    let points: Vec<Vec2> = (0..=last).map(at).collect();
    stroke(&points, false, 2.0, theme().ink);
    let shown = pointed.unwrap_or(last);
    for (i, p) in points.iter().enumerate() {
        let r = if i == shown { 5.5 } else { 4.0 };
        disc(p.x, p.y, r + 2.0, theme().page);
        disc(p.x, p.y, r, theme().ink);
    }

    let now = miniquad::date::now();
    let when = |i: usize| describe_last_played(Some(passes[i].date), now);
    let pass = &passes[shown];
    let mode = match pass.mode.as_str() {
        "melody" => say("Melody practice"),
        "rhythm" => say("Rhythm practice"),
        "recital" => say("Recital"),
        _ => say("Watch"),
    };
    let words = crate::say!("{when}: {share}, graded {grade} in {mode}", when = when(shown), share = percent(pass.accuracy), grade = pass.grade, mode = mode);
    ui.text_right(&words, words_at.0, words_at.1, 13.0, Weight::Regular, SOFT);
    let below = plot.y + plot.h + 22.0;
    if last > 0 && when(0) != when(last) {
        ui.text(&when(0), plot.x, below, 13.0, Weight::Regular, SOFT);
        ui.text_right(&when(last), plot.x + plot.w, below, 13.0, Weight::Regular, SOFT);
    }
}

/// a share in whole percent; all of it only when it is
fn percent(share: f32) -> String {
    let rounded = (share * 100.0).round();
    crate::i18n::percent(if share < 1.0 { rounded.min(99.0) } else { rounded })
}

/// how a film is coming along
fn filming(app: &mut App, ui: &mut Ui, place: Place) {
    let Some(shoot) = &app.shoot else { return };
    let (along, left, name) = (shoot.along(), shoot.seconds_left(), shoot.title.clone());
    let inner = place.inner(460.0);
    let (card, x) = place.card(ui, inner, 250.0);
    ui.text(say("Making the video"), x, card.y + 50.0, 20.0, Weight::Semi, 1.0);
    ui.text(&ui.fonts.fit(&name, 14.0, Weight::Regular, inner), x, card.y + 76.0, 14.0, Weight::Regular, SOFT);
    let y = card.y + 108.0;
    fill(x, y, inner, 6.0, 3.0, theme().edge);
    fill(x, y, (inner * along).max(6.0), 6.0, 3.0, theme().ink);
    let words = match left {
        _ if along >= 1.0 => say("Finishing").to_string(),
        None => say("Getting ready").into(),
        Some(s) if s < 60.0 => say("Less than a minute left").into(),
        Some(s) if s < 120.0 => say("About a minute left").into(),
        Some(s) => crate::say!("About {n} minutes left", n = crate::i18n::fixed(s / 60.0, 0)),
    };
    ui.text(&words, x, y + 32.0, 13.0, Weight::Regular, SOFT);
    ui.text_right(&(crate::i18n::percent(along * 100.0)), x + inner, y + 32.0, 13.0, Weight::Regular, 1.0);
    if ui.button(Rect::new(x, card.y + card.h - 72.0, inner, 40.0), None, say("Stop"), Face::Plain) {
        app.stop_filming();
    }
}
