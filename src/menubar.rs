//! What is in the menu bar of a Mac, and what each line of it does. The keys
//! written beside the lines work on every system; `window.rs` shows the menus
//! where there is a bar to show them in.

use macroquad::prelude::KeyCode;

use crate::app::{App, Reply, Screen};
use crate::cards::{self, Card};
use crate::keys;
use crate::labels::LabelKind;
use crate::menu::choose_music;
use crate::pane::{add_extension, loop_here, show_folder, Pane, Tab};
use crate::practice::{HandChoice, PracticeMode};
use crate::registry::YOUR_THEME;
use crate::settings::NoteShape;
use crate::extension::config_dir;
use crate::ui::Ui;

#[derive(Clone, PartialEq, Debug)]
pub enum Command {
    Settings,
    SettingsAt(Tab),
    Open,
    Progress,
    Rename,
    Undo,
    Cut,
    Copy,
    Paste,
    Find,
    SheetMusic,
    Straight,
    BarLines,
    OctaveLines,
    Paler,
    NoteNames(LabelKind),
    Theme(String),
    Wallpaper(String),
    HideBar,
    Sidebar,
    FullScreen,
    Home,
    Piece(String),
    Play,
    Beginning,
    Faster,
    Slower,
    Mode(PracticeMode),
    Hands(HandChoice),
    LoopFrom,
    LoopTo,
    EndLoop,
    Bookmark,
    Record,
    Recordings,
    Metronome,
    CountIn,
    /// what an extension can be asked to do: its id, and the action's
    Act(String, String),
    /// turn an extension on or off
    Switch(String),
    Extensions,
    AddExtension,
    MakeExtension,
    Files,
}

impl Command {
    /// what an extension calls it
    pub fn id(&self) -> String {
        let word = |word: String| word.to_lowercase();
        match self {
            Command::Settings => "settings".into(),
            Command::SettingsAt(tab) => format!("settings:{}", word(tab.name().into())),
            Command::Open => "open_file".into(),
            Command::Progress => "progress".into(),
            Command::Rename => "rename".into(),
            Command::Undo => "undo".into(),
            Command::Cut => "cut".into(),
            Command::Copy => "copy".into(),
            Command::Paste => "paste".into(),
            Command::Find => "find".into(),
            Command::SheetMusic => "sheet_music".into(),
            Command::Straight => "straight_notes".into(),
            Command::BarLines => "bar_lines".into(),
            Command::OctaveLines => "octave_lines".into(),
            Command::Paler => "paler_when_quiet".into(),
            Command::NoteNames(kind) => format!("note_labels:{}", word(format!("{kind:?}"))),
            Command::Theme(id) => format!("theme:{id}"),
            Command::Wallpaper(id) => format!("wallpaper:{id}"),
            Command::HideBar => "hide_top_bar".into(),
            Command::Sidebar => "side_bar".into(),
            Command::FullScreen => "full_screen".into(),
            Command::Home => "home".into(),
            Command::Piece(id) => format!("piece:{id}"),
            Command::Play => "play".into(),
            Command::Beginning => "beginning".into(),
            Command::Faster => "faster".into(),
            Command::Slower => "slower".into(),
            Command::Mode(mode) => format!("mode:{}", word(format!("{mode:?}"))),
            Command::Hands(hands) => format!("hands:{}", word(format!("{hands:?}"))),
            Command::LoopFrom => "loop_from".into(),
            Command::LoopTo => "loop_to".into(),
            Command::EndLoop => "end_loop".into(),
            Command::Bookmark => "bookmark".into(),
            Command::Record => "record".into(),
            Command::Recordings => "recordings".into(),
            Command::Metronome => "metronome".into(),
            Command::CountIn => "count_in".into(),
            Command::Act(extension, action) => format!("action:{extension}/{action}"),
            Command::Switch(extension) => format!("switch:{extension}"),
            Command::Extensions => "extensions".into(),
            Command::AddExtension => "add_extension".into(),
            Command::MakeExtension => "make_extension".into(),
            Command::Files => "show_files".into(),
        }
    }

    /// Why an extension can't have it, for the few it can't: what these do
    /// needs you, or is about the rest of your computer.
    pub fn yours(&self) -> Option<&'static str> {
        match self {
            Command::Open | Command::AddExtension => Some("this asks the person at the computer for a file. With its path, use add_file"),
            Command::Cut | Command::Copy | Command::Paste => Some("the clipboard belongs to the person at the computer"),
            _ => None,
        }
    }
}

/// a letter pressed together with Command, or Control where there is none
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Key {
    pub letter: char,
    pub shift: bool,
    /// only on a Mac
    pub option: bool,
    /// only on a Mac
    pub control: bool,
}

const LEFT: char = '\u{F702}';
const UP: char = '\u{F700}';
const DOWN: char = '\u{F701}';

impl Key {
    pub const fn of(letter: char) -> Key {
        Key { letter, shift: false, option: false, control: false }
    }

    /// with Shift: these are all left to extensions
    const fn shift(letter: char) -> Key {
        Key { shift: true, ..Key::of(letter) }
    }

    /// was it pressed just now, as the app itself hears it?
    fn pressed(&self) -> bool {
        let code = match self.letter {
            ',' => KeyCode::Comma,
            LEFT => KeyCode::Left,
            UP => KeyCode::Up,
            DOWN => KeyCode::Down,
            letter => match keys::of(letter.to_ascii_uppercase()) {
                Some(code) => code,
                None => return false,
            },
        };
        let shift = keys::down(KeyCode::LeftShift) || keys::down(KeyCode::RightShift);
        !self.option && !self.control && keys::command() && shift == self.shift && keys::pressed(code)
    }
}

/// what the system does without us
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum System {
    About,
    Hide,
    HideOthers,
    ShowAll,
    Quit,
    Close,
    Minimize,
    Zoom,
    Front,
    /// into full screen, or out of it if this is true
    FullScreen(bool),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Entry {
    Item { name: String, does: Command, key: Option<Key>, ticked: bool, on: bool },
    /// a menu in the menu
    More { name: String, lines: Vec<Entry> },
    Line,
    System(System),
}

impl Entry {
    fn key(mut self, new: Key) -> Entry {
        if let Entry::Item { key, .. } = &mut self {
            *key = Some(new);
        }
        self
    }

    fn ticked(mut self, yes: bool) -> Entry {
        if let Entry::Item { ticked, .. } = &mut self {
            *ticked = yes;
        }
        self
    }

    fn when(mut self, yes: bool) -> Entry {
        if let Entry::Item { on, .. } = &mut self {
            *on &= yes;
        }
        self
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Menu {
    pub name: String,
    pub lines: Vec<Entry>,
}

fn item(name: impl Into<String>, does: Command) -> Entry {
    Entry::Item { name: name.into(), does, key: None, ticked: false, on: true }
}

fn more(name: &str, lines: Vec<Entry>) -> Entry {
    Entry::More { name: name.into(), lines }
}

/// how many pieces the Go menu lists
const PIECES: usize = 12;

/// the whole bar, as it should be right now
pub fn menus(app: &App, ui: &Ui) -> Vec<Menu> {
    use Command::*;
    let menu = |name: &str, lines| Menu { name: name.into(), lines };
    let playing = app.screen == Screen::Player;
    let set = &app.settings;
    let typing = ui.typing();

    let ours = vec![
        Entry::System(System::About),
        Entry::Line,
        item("Settings…", Settings).key(Key::of(',')),
        Entry::Line,
        Entry::System(System::Hide),
        Entry::System(System::HideOthers),
        Entry::System(System::ShowAll),
        Entry::Line,
        Entry::System(System::Quit),
    ];
    let file = vec![
        item("Open…", Open).key(Key::of('o')),
        Entry::Line,
        item("Progress", Progress),
        item("Rename…", Rename),
        Entry::Line,
        Entry::System(System::Close),
    ];
    let undo = app.notice().is_some_and(|told| told.reply == Reply::Undo);
    let edit = vec![
        item(if undo { "Undo Remove" } else { "Undo" }, Undo).key(Key::of('z')).when(undo),
        Entry::Line,
        item("Cut", Cut).key(Key::of('x')).when(typing),
        item("Copy", Copy).key(Key::of('c')).when(typing),
        item("Paste", Paste).key(Key::of('v')).when(typing),
        Entry::Line,
        item("Find a Piece", Find).key(Key::of('f')),
    ];

    let names = LabelKind::note_choices().map(|kind| item(kind.name(), NoteNames(kind)).ticked(kind == set.note_labels));
    let own = set.own_theme.is_some().then_some(("Your Own", YOUR_THEME));
    let themes = app.registry.themes.iter().map(|t| (t.name.as_str(), t.id.as_str())).chain(own);
    let themes = themes.map(|(name, id)| item(name, Theme(id.into())).ticked(id == app.theme_id()));
    let papers = app.registry.wallpapers.iter().map(|w| item(&w.name, Wallpaper(w.id.clone())).ticked(w.id == set.wallpaper_id));
    let view = vec![
        item("Sheet Music", SheetMusic).key(Key::of('1')).ticked(set.sheet_music),
        item("Straight Notes", Straight).key(Key::of('2')).ticked(set.note_shape == NoteShape::Straight),
        item("Lines Between Bars", BarLines).ticked(set.bar_lines),
        item("Lines Between Octaves", OctaveLines).ticked(set.octave_lines),
        item("Paler When Quiet", Paler).ticked(set.show_loudness),
        more("Written on the Notes", names.into()),
        more("Theme", themes.collect()),
        more("Wallpaper", papers.collect()),
        Entry::Line,
        item("Sidebar", Sidebar).ticked(set.sidebar).when(!playing),
        item("Hide Top Bar While Playing", HideBar).ticked(set.focus),
        Entry::Line,
        Entry::System(System::FullScreen(app.full_screen)),
    ];

    let mut go = vec![item("Home", Home).key(Key::of('0')).when(playing || app.page.is_some())];
    if !app.library.pieces.is_empty() {
        go.push(Entry::Line);
        let mut pieces: Vec<_> = app.library.pieces.iter().collect();
        pieces.sort_by(|a, b| b.last_played.unwrap_or(0.0).total_cmp(&a.last_played.unwrap_or(0.0)));
        go.extend(pieces.into_iter().take(PIECES).map(|p| item(&p.title, Piece(p.id.clone())).ticked(playing && p.id == app.song.piece_id)));
    }

    let modes = [(PracticeMode::Watch, "Watch"), (PracticeMode::Melody, "Melody"), (PracticeMode::Rhythm, "Rhythm"), (PracticeMode::Recital, "Recital")];
    let hands = [(HandChoice::Both, "Both Hands"), (HandChoice::Left, "Left Hand"), (HandChoice::Right, "Right Hand")];
    let mut practice = vec![
        item(if app.is_playing() { "Pause" } else { "Play" }, Play).key(Key::of('p')),
        item("Back to the Beginning", Beginning).key(Key::of(LEFT)).when(playing),
        item("Faster", Faster).key(Key::of(UP)).when(set.tempo < 1.5),
        item("Slower", Slower).key(Key::of(DOWN)).when(set.tempo > 0.25),
        Entry::Line,
    ];
    practice.extend(modes.map(|(mode, name)| item(name, Mode(mode)).ticked(mode == set.practice_mode)));
    practice.push(Entry::Line);
    practice.extend(hands.map(|(hand, name)| item(name, Hands(hand)).ticked(hand == set.hand_choice)));
    practice.extend([
        Entry::Line,
        item("Loop from Here", LoopFrom).key(Key::of('[')).when(playing),
        item("Loop to Here", LoopTo).key(Key::of(']')).when(playing),
        item("End the Loop", EndLoop).when(playing && app.loop_region().is_some()),
        item("Mark This Moment", Bookmark).key(Key::of('d')).when(playing),
        Entry::Line,
        item(if app.is_recording() { "Stop Recording" } else { "Record Yourself" }, Record).key(Key::of('r')).when(playing),
        item("Your Recordings", Recordings).when(!here(app).is_empty()),
        Entry::Line,
        item("Metronome", Metronome).ticked(set.metronome),
        item("Count a Bar In", CountIn).ticked(set.count_in),
    ]);

    let mut extensions = Vec::new();
    for extension in app.extensions.iter().filter(|e| app.host.is_running(&e.id) && !e.actions.is_empty()) {
        let lines = extension.actions.iter().map(|action| {
            let line = item(&action.label, Act(extension.id.clone(), action.id.clone()));
            let line = line.when(playing || !action.is_for_the_player());
            match action.shortcut() {
                Some(letter) => line.key(Key::shift(letter.to_ascii_lowercase())),
                None => line,
            }
        });
        // one thing to do needs no menu of its own
        extensions.extend(if extension.actions.len() == 1 { lines.collect::<Vec<_>>() } else { vec![more(&extension.name, lines.collect())] });
    }
    if !extensions.is_empty() {
        extensions.push(Entry::Line);
    }
    let switches = app.extensions.iter().filter(|e| e.program.is_some());
    extensions.extend([
        more("Turned On", switches.map(|e| item(&e.name, Switch(e.id.clone())).ticked(app.host.is_running(&e.id))).collect()),
        Entry::Line,
        item("All Extensions", Extensions),
        item("Add an Extension…", AddExtension),
        item("Make an Extension", MakeExtension),
    ]);

    let window = vec![Entry::System(System::Minimize), Entry::System(System::Zoom), Entry::Line, Entry::System(System::Front)];
    let help = vec![item("Playing on This Keyboard", SettingsAt(Tab::Keyboard)), item("Making Extensions", MakeExtension), item("Show Your Files", Files)];
    let mut all = vec![
        menu("Subarashi Player", ours),
        menu("File", file),
        menu("Edit", edit),
        menu("View", view),
        menu("Go", go),
        menu("Practice", practice),
        menu("Extensions", extensions),
        menu("Window", window),
        menu("Help", help),
    ];
    // a card in front of everything wants its answer first
    if cards::showing(app) {
        all.iter_mut().for_each(|menu| menu.lines.iter_mut().for_each(asleep));
    }
    all
}

/// a line of the menus, and the names of the menus it is in
pub struct Listed {
    pub place: String,
    pub name: String,
    pub does: Command,
    pub ticked: bool,
    pub on: bool,
}

/// everything there is to choose in the menus, and what only has a key or a
/// button elsewhere
pub fn listed(menus: &[Menu], app: &App) -> Vec<Listed> {
    fn gather(lines: &[Entry], place: &str, into: &mut Vec<Listed>) {
        for line in lines {
            match line {
                Entry::Item { name, does, ticked, on, .. } => into.push(Listed { place: place.into(), name: name.clone(), does: does.clone(), ticked: *ticked, on: *on }),
                Entry::More { name, lines } => gather(lines, &format!("{place} > {name}"), into),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    menus.iter().for_each(|menu| gather(&menu.lines, &menu.name, &mut out));
    out.push(Listed { place: "View".into(), name: "Full Screen".into(), does: Command::FullScreen, ticked: app.full_screen, on: true });
    out.extend(Tab::ALL.map(|tab| Listed { place: "Settings".into(), name: tab.name().into(), does: Command::SettingsAt(tab), ticked: false, on: !cards::showing(app) }));
    // the menus name a page of Settings or two themselves
    let mut seen = std::collections::HashSet::new();
    out.retain(|line| seen.insert(line.does.id()));
    out
}

fn asleep(entry: &mut Entry) {
    match entry {
        Entry::Item { on, does, .. } => *on &= matches!(does, Command::Cut | Command::Copy | Command::Paste),
        Entry::More { lines, .. } => lines.iter_mut().for_each(asleep),
        _ => {}
    }
}

/// what the keys pressed just now ask for
pub fn keyed(menus: &[Menu]) -> Option<Command> {
    fn look(lines: &[Entry]) -> Option<Command> {
        lines.iter().find_map(|line| match line {
            Entry::Item { does, key: Some(key), on: true, .. } => key.pressed().then(|| does.clone()),
            Entry::More { lines, .. } => look(lines),
            _ => None,
        })
    }
    menus.iter().find_map(|menu| look(&menu.lines))
}

/// the piece you are in, or on Home the one at the top
fn here(app: &App) -> String {
    if app.screen == Screen::Player { app.song.piece_id.clone() } else { app.library.current_id.clone() }
}

pub fn perform(command: Command, app: &mut App, pane: &mut Pane, ui: &mut Ui) {
    let here = here(app);
    app.menu = None;
    match command {
        Command::Settings => pane.toggle(),
        Command::SettingsAt(tab) => pane.open(tab),
        Command::Open => {
            if let Some(path) = choose_music() {
                app.import_and_open(&path);
            }
        }
        Command::Progress => app.card = Some(Card::Progress(here)),
        Command::Rename => {
            if let Some(piece) = app.library.piece(&here) {
                app.card = Some(Card::Rename { piece: here, title: piece.title.clone(), composer: piece.subtitle.clone() });
                ui.type_in("rename-title");
            }
        }
        Command::Undo => app.answer_notice(),
        Command::Cut => ui.copy(true),
        Command::Copy => ui.copy(false),
        Command::Paste => ui.paste(),
        Command::Find => {
            pane.close();
            if app.screen == Screen::Player {
                app.go_home();
            }
            ui.type_in("search");
        }
        Command::Home => {
            pane.close();
            app.page = None;
            app.go_home();
        }
        Command::Theme(id) => app.choose_theme(&id),
        Command::Piece(id) => {
            if app.screen == Screen::Library || id != app.song.piece_id {
                app.open_or_say(&id);
            }
        }
        Command::FullScreen => app.toggle_full_screen(),
        Command::Play => {
            if app.screen == Screen::Library {
                app.open_or_say(&here);
            } else {
                app.toggle_play();
            }
        }
        Command::Beginning => app.seek(0.0),
        Command::Faster | Command::Slower => {
            let step = if command == Command::Faster { 0.05 } else { -0.05 };
            app.settings.tempo = ((app.settings.tempo + step) * 20.0).round() / 20.0;
            app.settings.tempo = app.settings.tempo.clamp(0.25, 1.5);
            app.speed_changed();
            app.unsaved = true;
            app.say(format!("Speed {:.0}%", app.settings.tempo * 100.0));
        }
        Command::Mode(mode) => {
            app.settings.practice_mode = mode;
            if mode == PracticeMode::Recital {
                app.settings.tempo = 1.0;
            }
            app.apply_practice_setup();
            app.unsaved = true;
        }
        Command::Hands(hands) => {
            app.settings.hand_choice = hands;
            app.apply_practice_setup();
            app.unsaved = true;
        }
        Command::LoopFrom => loop_here(app, 0),
        Command::LoopTo => loop_here(app, 1),
        Command::EndLoop => app.set_loop_region(None),
        Command::Bookmark => {
            app.library.add_bookmark(&here, app.position());
            app.library.save();
            app.say("This moment is marked");
        }
        Command::Record => app.toggle_recording(),
        Command::Recordings => app.card = Some(Card::takes(app, &here)),
        Command::Act(extension, action) => {
            let found = app.extensions.iter().find(|e| e.id == extension);
            let found = found.and_then(|e| e.actions.iter().find(|a| a.id == action).map(|a| (e.clone(), a.clone())));
            if let Some((extension, action)) = found {
                app.act(&extension, &action, &here);
            }
        }
        Command::Switch(id) => {
            if app.host.is_running(&id) {
                app.turn_off_extension(&id);
            } else if let Some(extension) = app.extensions.iter().find(|e| e.id == id).cloned() {
                app.card = Some(Card::Allow { extension, then: None });
            }
        }
        Command::Extensions => pane.open_extension(None),
        Command::AddExtension => add_extension(app),
        Command::MakeExtension => pane.open_making(),
        Command::Files => show_folder(app, &config_dir()),
        Command::SheetMusic
        | Command::Straight
        | Command::BarLines
        | Command::OctaveLines
        | Command::Paler
        | Command::NoteNames(_)
        | Command::Wallpaper(_)
        | Command::HideBar
        | Command::Sidebar
        | Command::Metronome
        | Command::CountIn => {
            let set = &mut app.settings;
            match command {
                Command::SheetMusic => set.sheet_music ^= true,
                Command::Straight => set.note_shape = if set.note_shape == NoteShape::Straight { NoteShape::Slanted } else { NoteShape::Straight },
                Command::BarLines => set.bar_lines ^= true,
                Command::OctaveLines => set.octave_lines ^= true,
                Command::Paler => set.show_loudness ^= true,
                Command::NoteNames(kind) => set.note_labels = kind,
                Command::HideBar => set.focus ^= true,
                Command::Sidebar => set.sidebar ^= true,
                Command::Metronome => set.metronome ^= true,
                Command::CountIn => set.count_in ^= true,
                Command::Wallpaper(id) => app.choose_wallpaper(&id),
                _ => {}
            }
            app.look_changed();
            app.unsaved = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_puts_the_menus_to_sleep_but_for_typing() {
        let mut lines = vec![item("Home", Command::Home), item("Paste", Command::Paste), more("More", vec![item("Open", Command::Open)])];
        lines.iter_mut().for_each(asleep);
        let on = |line: &Entry| matches!(line, Entry::Item { on: true, .. });
        assert!(!on(&lines[0]) && on(&lines[1]));
        assert!(matches!(&lines[2], Entry::More { lines, .. } if !on(&lines[0])));
    }
}
