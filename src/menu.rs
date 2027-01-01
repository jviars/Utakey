//! The small menu that opens under a button, on Home and in the player.

use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

use crate::app::incoming::MUSIC;
use crate::i18n::say;
use crate::app::App;
use crate::cards::{open, Card};
use crate::extension::{Action, Extension};
use crate::keys;
use crate::library::PieceEntry;
use crate::menubar::{perform, Command};
use crate::pane::{add_picture, add_sound, Pane, Tab};
use crate::registry::YOUR_THEME;
use crate::render::gfx::{fill, Shape};
use crate::render::palette::SOFT;
use crate::render::theme::theme;
use crate::render::words::Weight;
use crate::ui::{draw_icon, Icon, Ui};

const LAYER: u8 = 7;
const LINE: f32 = 38.0;
/// with a sentence beneath the name
const TALL_LINE: f32 = 56.0;
/// around the thin line between two groups
const BETWEEN: f32 = 13.0;

/// the order pieces are listed in
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Order {
    LastPlayed,
    Added,
    Favourites,
    Title,
    Easiest,
    Length,
    Reached,
}

impl Order {
    pub const ALL: [Order; 7] = [Order::LastPlayed, Order::Added, Order::Favourites, Order::Title, Order::Easiest, Order::Length, Order::Reached];

    pub fn name(self) -> &'static str {
        match self {
            Order::LastPlayed => say("Recently played"),
            Order::Added => say("Newest first"),
            Order::Favourites => say("Favourites first"),
            Order::Title => say("By title"),
            Order::Easiest => say("Easiest first"),
            Order::Length => say("Longest first"),
            Order::Reached => say("Furthest along"),
        }
    }
}

/// what happens when a line is picked
pub enum Deed {
    Show(Card),
    Act(Extension, Action, String),
    Sort(Order),
    /// choose a file and play it
    OpenFile,
    FullScreen,
    Record,
    Recordings(String),
    /// the same as a line of the menu bar
    Do(Command),
    /// a song in the Studio, by its id
    CopySong(String),
    RemoveSong(String),
    /// what notes snap to there
    Snap(usize),
    /// a piece becomes a song
    ToStudio(String),
    /// one of those you like best, or no longer
    Favourite(String),
    /// all the music in a folder
    AddFolder,
    /// colours of your own
    OwnTheme,
    AddSound,
    AddPicture,
}

pub struct Item {
    icon: Option<Icon>,
    name: String,
    /// a few words beneath the name
    hint: String,
    /// a new group begins with it
    apart: bool,
    deed: Deed,
}

impl Item {
    pub fn new(icon: Option<Icon>, name: impl Into<String>, deed: Deed) -> Self {
        Item { icon, name: name.into(), hint: String::new(), apart: false, deed }
    }

    fn tall(&self) -> f32 {
        if self.hint.is_empty() { LINE } else { TALL_LINE }
    }
}

pub struct Menu {
    /// the button it belongs to
    from: Rect,
    items: Vec<Item>,
    /// its left edge is in line with the button, not its right one
    left: bool,
}

impl Menu {
    pub fn under(from: Rect, items: Vec<Item>) -> Self {
        Menu { from, items, left: false }
    }

    /// everything there is to make or to bring in
    pub fn of_new_things(app: &App, from: Rect) -> Self {
        let item = |icon, name: &str, hint: &str, deed| Item { hint: hint.into(), ..Item::new(Some(icon), name, deed) };
        // there is one theme of your own, and it may be there already
        let theme = if app.settings.own_theme.is_some() { say("Your theme") } else { say("New theme") };
        let mut items = vec![
            item(Icon::Note, say("New song"), &crate::say!("Drop in a {kinds} file", kinds = app.kinds_of_music()), Deed::Do(Command::NewSong)),
            item(Icon::Folder, say("A folder of music"), say("Everything in it that can be played"), Deed::AddFolder),
            item(Icon::Keys, say("Scales and exercises"), say("In any key, with the fingering"), Deed::Do(Command::Exercises)),
            item(Icon::Roll, say("Studio song"), say("Write or record something of your own"), Deed::Do(Command::StudioSong)),
            item(Icon::Look, theme, say("Your own colours for the whole app"), Deed::OwnTheme),
            item(Icon::Tiles, say("New extension"), say("Start from a small one that works"), Deed::Do(Command::MakeExtension)),
            item(Icon::Fetch, say("Add an extension"), say("A .utaext file somebody gave you"), Deed::Do(Command::AddExtension)),
            item(Icon::Sound, say("Add a piano sound"), say("Any SoundFont with a piano in it"), Deed::AddSound),
            item(Icon::Folder, say("Add a wallpaper"), say("A picture to have behind the notes"), Deed::AddPicture),
        ];
        items[6].apart = true;
        Menu { from, items, left: true }
    }

    /// is this the button it came from?
    pub fn is_from(&self, button: Rect) -> bool {
        self.from == button
    }

    /// what can be done with a piece; the player can also open another
    pub fn about_piece(app: &App, piece: &PieceEntry, from: Rect, in_player: bool) -> Self {
        let id = &piece.id;
        let item = |icon, name: &str, deed| Item::new(Some(icon), name, deed);
        let mut items = vec![
            item(Icon::Chart, say("Progress"), Deed::Show(Card::Progress(id.clone()))),
            item(Icon::Heart, if piece.favourite { say("No longer a favourite") } else { say("Add to favourites") }, Deed::Favourite(id.clone())),
        ];
        for extension in &app.extensions {
            for action in extension.actions.iter().filter(|a| a.is_for_a_piece()) {
                items.push(item(Icon::Outward, &action.label, Deed::Act(extension.clone(), action.clone(), id.clone())));
            }
        }
        items.push(item(Icon::Roll, say("Open in Studio"), Deed::ToStudio(id.clone())));
        items.push(item(Icon::Pencil, say("Rename"), Deed::Show(Card::Rename { piece: id.clone(), title: piece.display_title(), composer: piece.display_subtitle().to_string() })));
        if in_player {
            items.insert(0, item(Icon::Record, if app.is_recording() { say("Stop recording") } else { say("Record yourself") }, Deed::Record));
        }
        let at = 1 + in_player as usize;
        items.insert(at, item(Icon::Sound, say("Your recordings"), Deed::Recordings(id.clone())));
        if in_player {
            for extension in app.extensions.iter().filter(|e| app.host.is_running(&e.id)) {
                for action in extension.actions.iter().filter(|a| a.is_for_the_player()) {
                    items.push(item(Icon::Tiles, &action.label, Deed::Act(extension.clone(), action.clone(), id.clone())));
                }
            }
            items.push(item(Icon::Folder, say("Open a file"), Deed::OpenFile));
            items.push(item(Icon::Whole, if app.full_screen { say("Leave full screen") } else { say("Full screen") }, Deed::FullScreen));
        } else if piece.path.is_some() {
            // the piece that comes with the app stays
            items.push(item(Icon::Bin, say("Remove"), Deed::Show(Card::RemovePiece(id.clone()))));
        }
        Menu::under(from, items)
    }
}

/// before anything answers the mouse: a click anywhere else only closes it
pub fn announce(app: &App, ui: &mut Ui, sw: f32, sh: f32) {
    if app.menu.is_some() {
        ui.cover(LAYER, Rect::new(0.0, 0.0, sw, sh));
    }
}

pub fn update_and_draw(app: &mut App, pane: &mut Pane, ui: &mut Ui, sw: f32, sh: f32) {
    let Some(menu) = &app.menu else { return };
    ui.on_layer(LAYER);
    let widest = menu.items.iter().map(|i| {
        let beneath = if i.hint.is_empty() { 0.0 } else { ui.fonts.width(&i.hint, 13.0, Weight::Regular) + 16.0 };
        ui.fonts.width(&i.name, 14.0, Weight::Regular).max(beneath)
    });
    let widest = widest.fold(0.0, f32::max);
    let tall: f32 = menu.items.iter().map(|i| i.tall() + if i.apart { BETWEEN } else { 0.0 }).sum();
    let (w, h) = ((widest + 66.0).clamp(180.0, sw - 24.0).round(), tall + 12.0);
    let below = menu.from.y + menu.from.h + 6.0;
    // it comes out from under its button, up or down
    let y = if below + h > sh - 12.0 { (menu.from.y - h - 6.0).max(12.0) + ui.rise / 2.0 } else { below - ui.rise / 2.0 };
    let x = if menu.left { menu.from.x.min(sw - w - 12.0) } else { menu.from.x + menu.from.w - w };
    let rect = Rect::new(x.max(12.0).round(), y.round(), w, h);
    ui.sheet(rect, 14.0);
    let mut picked = None;
    let mut top = rect.y + 6.0;
    for (i, item) in menu.items.iter().enumerate() {
        if item.apart {
            draw_rectangle(rect.x + 14.0, top + (BETWEEN - 1.0) / 2.0, w - 28.0, 1.0, theme().line);
            top += BETWEEN;
        }
        let line = Rect::new(rect.x + 6.0, top, w - 12.0, item.tall());
        top += line.h;
        let hover = ui.hover(line);
        if hover > 0.0 {
            fill(line.x, line.y, line.w, line.h, 9.0, ui.ink(0.06 * hover));
        }
        let cy = line.y + line.h / 2.0;
        if !item.hint.is_empty() {
            // on a small tile, as extensions have theirs
            let tile = Shape::new(Rect::new(line.x + 8.0, cy - 18.0, 36.0, 36.0), 10.0);
            tile.fill(if hover > 0.5 { theme().page } else { theme().panel });
            tile.outline(1.0, ui.ink(0.06));
            if let Some(icon) = item.icon {
                draw_icon(icon, line.x + 26.0, cy, 18.0, ui.ink(1.0));
            }
            ui.text(&item.name, line.x + 56.0, cy - 3.0, 14.0, Weight::Medium, 1.0);
            ui.text(&item.hint, line.x + 56.0, cy + 15.0, 13.0, Weight::Regular, SOFT);
        } else {
            if let Some(icon) = item.icon {
                draw_icon(icon, line.x + 20.0, cy, 17.0, ui.ink(SOFT));
            }
            ui.text(&item.name, line.x + 40.0, cy + 5.0, 14.0, Weight::Regular, 1.0);
        }
        if ui.clicked(line) {
            picked = Some(i);
        }
    }
    let away = keys::pressed(KeyCode::Escape) || crate::cards::showing(app) || !rect.contains(ui.mouse) && ui.pressed(Rect::new(0.0, 0.0, sw, sh));
    ui.on_layer(0);
    if let Some(i) = picked {
        let Some(mut menu) = app.menu.take() else { return };
        match menu.items.swap_remove(i).deed {
            Deed::Show(card) => {
                if matches!(card, Card::Rename { .. } | Card::NameSong { .. }) {
                    ui.type_in("rename-title");
                }
                app.card = Some(card);
            }
            Deed::Act(extension, action, piece) => app.act(&extension, &action, &piece),
            Deed::Sort(order) => {
                app.settings.order = order;
                app.unsaved = true;
            }
            Deed::Favourite(id) => app.toggle_favourite(&id),
            Deed::AddFolder => {
                let folders = rfd::FileDialog::new().set_title(say("Which folder?")).pick_folders().unwrap_or_default();
                crate::cards::take(app, folders);
            }
            Deed::OpenFile => {
                let files = choose_music(app);
                open(app, files);
            }
            Deed::FullScreen => app.toggle_full_screen(),
            Deed::Record => app.toggle_recording(),
            Deed::Recordings(piece) => app.card = Some(Card::takes(&piece)),
            Deed::Do(command) => perform(command, app, pane, ui),
            Deed::CopySong(id) => app.or_say(|app| app.copy_song(&id)),
            Deed::RemoveSong(id) => app.remove_song(&id),
            Deed::Snap(i) => app.studio.snap = Some(i),
            Deed::ToStudio(piece) => app.or_say(|app| app.piece_to_song(&piece).map(|_| ())),
            Deed::OwnTheme => {
                app.choose_theme(YOUR_THEME);
                pane.open(Tab::Look);
            }
            Deed::AddSound => add_sound(app),
            Deed::AddPicture => add_picture(app),
        }
    } else if away || ui.scrolled() {
        app.menu = None;
    }
}

/// music from the computer; what an extension turns into music counts too
pub fn choose_music(app: &App) -> Vec<std::path::PathBuf> {
    let more = app.turned_into_music();
    let ends: Vec<&str> = MUSIC.into_iter().chain(more.iter().map(String::as_str)).collect();
    rfd::FileDialog::new().add_filter(app.kinds_of_music(), &ends).pick_files().unwrap_or_default()
}
