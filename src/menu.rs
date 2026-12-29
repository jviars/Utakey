//! The small menu that opens under a button, on Home and in the player.

use macroquad::prelude::*;

use crate::app::App;
use crate::cards::Card;
use crate::extension::{Action, Extension};
use crate::keys;
use crate::library::PieceEntry;
use crate::render::gfx::fill;
use crate::render::palette::SOFT;
use crate::render::words::Weight;
use crate::ui::{draw_icon, Icon, Ui};

const LAYER: u8 = 7;
const LINE: f32 = 38.0;

/// the order pieces are listed in
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Order {
    #[default]
    LastPlayed,
    Title,
    Length,
    Reached,
}

impl Order {
    pub const ALL: [Order; 4] = [Order::LastPlayed, Order::Title, Order::Length, Order::Reached];

    pub fn name(self) -> &'static str {
        match self {
            Order::LastPlayed => "Recently played",
            Order::Title => "By title",
            Order::Length => "Longest first",
            Order::Reached => "Furthest along",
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
}

pub struct Item {
    pub icon: Option<Icon>,
    pub name: String,
    pub deed: Deed,
}

pub struct Menu {
    /// the button it belongs to
    from: Rect,
    items: Vec<Item>,
}

impl Menu {
    pub fn under(from: Rect, items: Vec<Item>) -> Self {
        Menu { from, items }
    }

    /// what can be done with a piece; the player can also open another
    pub fn about_piece(app: &App, piece: &PieceEntry, from: Rect, in_player: bool) -> Self {
        let id = &piece.id;
        let item = |icon, name: &str, deed| Item { icon: Some(icon), name: name.to_string(), deed };
        let mut items = vec![item(Icon::Chart, "Progress", Deed::Show(Card::Progress(id.clone())))];
        for extension in &app.extensions {
            for action in extension.actions.iter().filter(|a| a.is_for_a_piece()) {
                items.push(item(Icon::Outward, &action.label, Deed::Act(extension.clone(), action.clone(), id.clone())));
            }
        }
        items.push(item(Icon::Pencil, "Rename", Deed::Show(Card::Rename { piece: id.clone(), title: piece.title.clone(), composer: piece.subtitle.clone() })));
        if in_player {
            items.insert(0, item(Icon::Record, if app.is_recording() { "Stop recording" } else { "Record yourself" }, Deed::Record));
        }
        let at = 1 + in_player as usize;
        items.insert(at, item(Icon::Sound, "Your recordings", Deed::Recordings(id.clone())));
        if in_player {
            for extension in app.extensions.iter().filter(|e| app.host.is_running(&e.id)) {
                for action in extension.actions.iter().filter(|a| a.is_for_the_player()) {
                    items.push(item(Icon::Tiles, &action.label, Deed::Act(extension.clone(), action.clone(), id.clone())));
                }
            }
            items.push(item(Icon::Folder, "Open a file", Deed::OpenFile));
            items.push(item(Icon::Whole, if app.full_screen { "Leave full screen" } else { "Full screen" }, Deed::FullScreen));
        } else if piece.path.is_some() {
            // the piece that comes with the app stays
            items.push(item(Icon::Bin, "Remove", Deed::Show(Card::RemovePiece(id.clone()))));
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

pub fn update_and_draw(app: &mut App, ui: &mut Ui, sw: f32, sh: f32) {
    let Some(menu) = &app.menu else { return };
    ui.on_layer(LAYER);
    let widest = menu.items.iter().map(|i| ui.fonts.width(&i.name, 14.0, Weight::Regular)).fold(0.0, f32::max);
    let (w, h) = ((widest + 66.0).clamp(180.0, sw - 24.0).round(), menu.items.len() as f32 * LINE + 12.0);
    let below = menu.from.y + menu.from.h + 6.0;
    // it comes out from under its button, up or down
    let y = if below + h > sh - 12.0 { (menu.from.y - h - 6.0).max(12.0) + ui.rise / 2.0 } else { below - ui.rise / 2.0 };
    let rect = Rect::new((menu.from.x + menu.from.w - w).max(12.0).round(), y.round(), w, h);
    ui.sheet(rect, 14.0);
    let mut picked = None;
    for (i, item) in menu.items.iter().enumerate() {
        let line = Rect::new(rect.x + 6.0, rect.y + 6.0 + i as f32 * LINE, w - 12.0, LINE);
        let hover = ui.hover(line);
        if hover > 0.0 {
            fill(line.x, line.y, line.w, line.h, 9.0, ui.ink(0.06 * hover));
        }
        let cy = line.y + LINE / 2.0;
        if let Some(icon) = item.icon {
            draw_icon(icon, line.x + 20.0, cy, 17.0, ui.ink(SOFT));
        }
        ui.text(&item.name, line.x + 40.0, cy + 5.0, 14.0, Weight::Regular, 1.0);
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
                if matches!(card, Card::Rename { .. }) {
                    ui.type_in("rename-title");
                }
                app.card = Some(card);
            }
            Deed::Act(extension, action, piece) => app.act(&extension, &action, &piece),
            Deed::Sort(order) => app.order = order,
            Deed::OpenFile => {
                if let Some(path) = choose_music() {
                    app.import_and_open(&path);
                }
            }
            Deed::FullScreen => app.toggle_full_screen(),
            Deed::Record => app.toggle_recording(),
            Deed::Recordings(piece) => app.card = Some(Card::takes(app, &piece)),
        }
    } else if away || ui.scrolled() {
        app.menu = None;
    }
}

pub fn choose_music() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new().add_filter("MIDI and MusicXML", &["mid", "midi", "musicxml", "mxl", "xml"]).pick_file()
}
