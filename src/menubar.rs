//! What is in the menu bar of a Mac, and what each line of it does. The keys
//! written beside the lines work on every system; `window.rs` shows the menus
//! where there is a bar to show them in.

use macroquad::prelude::KeyCode;

use crate::i18n::say;
use crate::app::{App, Place, Place as Room, Screen};
use crate::cards::{self, Card};
use crate::keys;
use crate::labels::LabelKind;
use crate::menu::choose_music;
use crate::pane::{add_extension, loop_here, show_folder, Pane, Tab};
use crate::practice::{HandChoice, PracticeMode};
use crate::settings::NoteShape;
use crate::studio::Picked;
use crate::extension::config_dir;
use crate::registry::YOUR_THEME;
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
    Place(Place),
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
    CoverMode,
    CountIn,
    /// what an extension can be asked to do: its id, and the action's
    Act(String, String),
    /// turn an extension on or off
    Switch(String),
    NewSong,
    Exercises,
    Extensions,
    AddExtension,
    MakeExtension,
    Files,
    /// an empty song in the Studio, or what you played last
    StudioSong,
    KeepPlaying,
    /// the piece you are in, to work on
    ToStudio,
    ExportMidi,
    ExportSound,
    ToPieces,
    Redo,
    SelectAll,
    Duplicate,
    /// the bars that are chosen, as a pattern
    SavePattern,
    Delete,
}

impl Command {
    /// what an extension calls it
    pub fn id(&self) -> String {
        let word = |word: String| word.to_lowercase();
        match self {
            Command::Settings => "settings".into(),
            Command::SettingsAt(tab) => format!("settings:{}", tab.id()),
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
            Command::Place(place) => word(format!("{place:?}")),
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
            Command::CoverMode => "cover_mode".into(),
            Command::CountIn => "count_in".into(),
            Command::Act(extension, action) => format!("action:{extension}/{action}"),
            Command::Switch(extension) => format!("switch:{extension}"),
            Command::NewSong => "new_song".into(),
            Command::Exercises => "exercises".into(),
            Command::Extensions => "extensions".into(),
            Command::AddExtension => "add_extension".into(),
            Command::MakeExtension => "make_extension".into(),
            Command::Files => "show_files".into(),
            Command::StudioSong => "studio_song".into(),
            Command::KeepPlaying => "keep_playing".into(),
            Command::ToStudio => "open_in_studio".into(),
            Command::ExportMidi => "export_midi".into(),
            Command::ExportSound => "export_sound".into(),
            Command::ToPieces => "add_to_pieces".into(),
            Command::Redo => "redo".into(),
            Command::SelectAll => "select_all".into(),
            Command::Duplicate => "duplicate".into(),
            Command::SavePattern => "save_pattern".into(),
            Command::Delete => "delete".into(),
        }
    }

    /// Why an extension can't have it, for the few it can't: what these do
    /// needs you, or is about the rest of your computer.
    pub fn yours(&self) -> Option<&'static str> {
        match self {
            Command::Open | Command::AddExtension => Some("this asks the person at the computer for a file. With its path, use add_file"),
            Command::ExportMidi | Command::ExportSound => Some("this asks the person at the computer where to save it. With a path, use export_song"),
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

    /// with Shift: these are left to extensions, but for Z
    const fn shift(letter: char) -> Key {
        Key { shift: true, ..Key::of(letter) }
    }

    /// what is written on the keys to press, one by one
    fn caps(&self) -> Vec<String> {
        let mac = cfg!(target_os = "macos");
        let held = [(self.control, "Ctrl"), (self.option, "Option"), (self.shift, "Shift"), (true, if mac { "Cmd" } else { "Ctrl" })];
        let letter = match self.letter {
            LEFT => "Left".into(),
            UP => "Up".into(),
            DOWN => "Down".into(),
            letter => letter.to_uppercase().to_string(),
        };
        held.iter().filter(|(on, _)| *on).map(|(_, name)| name.to_string()).chain([letter]).collect()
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
    /// `name` is what people read; `machine` is the stable English name an
    /// extension or assistant can ask for, even when the first is translated
    Item { name: String, machine: String, does: Command, key: Option<Key>, ticked: bool, on: bool },
    /// a menu in the menu, with the same separation
    More { name: String, machine: String, lines: Vec<Entry> },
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
    /// stable machine identity: the system looks for Window and Help by it
    pub id: String,
    /// what people read, translated
    pub name: String,
    pub lines: Vec<Entry>,
}

fn item_with(name: impl Into<String>, machine: impl Into<String>, does: Command) -> Entry {
    Entry::Item { name: name.into(), machine: machine.into(), does, key: None, ticked: false, on: true }
}

/// one whose interface words are a translation of this stable English source
fn item_key(key: &'static str, does: Command) -> Entry {
    item_with(say(key), key, does)
}

/// one whose name is already what it is: your content, or an extension's
fn item(name: impl Into<String>, does: Command) -> Entry {
    let name = name.into();
    item_with(name.clone(), name, does)
}

fn more_with(name: impl Into<String>, machine: impl Into<String>, lines: Vec<Entry>) -> Entry {
    Entry::More { name: name.into(), machine: machine.into(), lines }
}

fn more_key(key: &'static str, lines: Vec<Entry>) -> Entry {
    more_with(say(key), key, lines)
}

fn more(name: &str, lines: Vec<Entry>) -> Entry {
    more_with(name, name, lines)
}

/// how many pieces the Go menu lists
const PIECES: usize = 12;

/// the whole bar, as it should be right now
pub fn menus(app: &App, ui: &Ui) -> Vec<Menu> {
    use Command::*;
    let menu = |id: &str, name: &str, lines| Menu { id: id.into(), name: name.into(), lines };
    let playing = app.screen == Screen::Player;
    let set = &app.settings;
    let typing = ui.typing();
    let studio = app.work();

    let ours = vec![
        Entry::System(System::About),
        Entry::Line,
        item_key("Settings…", Settings).key(Key::of(',')),
        Entry::Line,
        Entry::System(System::Hide),
        Entry::System(System::HideOthers),
        Entry::System(System::ShowAll),
        Entry::Line,
        Entry::System(System::Quit),
    ];
    let mut file = vec![
        item_key("New Song…", NewSong).key(Key::of('n')),
        item_key("New Studio Song", StudioSong),
        item_key("Scales and Exercises…", Exercises),
        item_key("Open…", Open).key(Key::of('o')),
        Entry::Line,
        item_key("Progress", Progress).when(studio.is_none()),
        item_key("Rename…", Rename),
        Entry::Line,
    ];
    file.extend(match studio {
        Some(_) => vec![item_key("Export as MIDI…", ExportMidi), item_key("Export as Sound…", ExportSound), item_key("Add to Your Pieces", ToPieces)],
        None => vec![item_key("Open in Studio", ToStudio).when(!here(app).is_empty())],
    });
    file.extend([item_key("Keep What I Just Played", KeepPlaying).when(app.memory.has_music()), Entry::Line, Entry::System(System::Close)]);
    // what was just removed comes first, then the last step in the Studio
    let undo = app.notice().and_then(|told| told.reply.undoes());
    let undo = undo.map(|name| {
        let shown = match name {
            "Undo Remove" => say("Undo Remove"),
            "Undo Reset" => say("Undo Reset"),
            other => other,
        };
        (name.to_string(), shown.to_string())
    });
    let step = |name: Option<&str>| name.filter(|_| !typing).map(str::to_string);
    let (back, forth) = (step(studio.and_then(|w| w.undoes())), step(studio.and_then(|w| w.redoes())));
    let named = |undoing: bool, step: &Option<String>| {
        let word = if undoing { "Undo" } else { "Redo" };
        let machine = step.as_ref().map_or(word.into(), |step| format!("{word} {}", title_case(step)));
        let shown = if let Some(step) = step {
            let step = crate::studio::undo_step(step);
            let step = if matches!(crate::i18n::current(), crate::i18n::Language::English | crate::i18n::Language::Pseudo) { title_case(step) } else { step.to_string() };
            if undoing { crate::say!("Undo {step}", step = step) } else { crate::say!("Redo {step}", step = step) }
        } else if undoing {
            say("Undo").into()
        } else {
            say("Redo").into()
        };
        (machine, shown)
    };
    let picked = studio.is_some_and(|w| w.picked != Picked::Nothing) && !typing;
    let can_undo = undo.is_some() || back.is_some();
    let (undo_machine, undo_shown) = undo.unwrap_or_else(|| named(true, &back));
    let (redo_machine, redo_shown) = named(false, &forth);
    let mut edit = vec![
        item_with(undo_shown, undo_machine, Undo).key(Key::of('z')).when(can_undo),
        item_with(redo_shown, redo_machine, Redo).when(forth.is_some()),
        Entry::Line,
        item_key("Cut", Cut).key(Key::of('x')).when(typing || picked),
        item_key("Copy", Copy).key(Key::of('c')).when(typing || picked),
        item_key("Paste", Paste).key(Key::of('v')).when(typing || studio.is_some() && app.studio.clip.is_some()),
        item_key("Delete", Delete).when(picked),
        Entry::Line,
        item_key("Select All Notes", SelectAll).when(studio.is_some() && !typing),
        item_key("Duplicate", Duplicate).when(picked),
        item_key("Save Bars as a Pattern", SavePattern).when(picked),
        Entry::Line,
        item_key("Find a Piece", Find).key(Key::of('f')),
    ];
    // elsewhere these keys are something else, or an extension's
    if studio.is_some() {
        for line in &mut edit {
            let Entry::Item { does, key, .. } = line else { continue };
            *key = match does {
                Redo => Some(Key::shift('z')),
                SelectAll => Some(Key::of('a')),
                Duplicate => Some(Key::of('d')),
                _ => *key,
            };
        }
    }

    let names: Vec<_> = LabelKind::note_choices().into_iter().map(|kind| item_with(kind.name(), kind.machine_name(), NoteNames(kind)).ticked(kind == set.note_labels)).collect();
    let themes = app.themes().into_iter().filter(|t| !t.looks.is_empty());
    let themes = themes.map(|t| {
        let machine = if t.id == YOUR_THEME { "Your Own" } else { t.machine.as_str() };
        item_with(t.name, machine, Theme(t.id.clone())).ticked(t.id == app.theme_id())
    });
    let papers = app.registry.wallpapers.iter().map(|w| item_with(w.display_name(), &w.name, Wallpaper(w.id.clone())).ticked(w.id == set.wallpaper_id));
    let view = vec![
        item_key("Sheet Music", SheetMusic).key(Key::of('1')).ticked(set.sheet_music),
        item_key("Straight Notes", Straight).key(Key::of('2')).ticked(set.note_shape == NoteShape::Straight),
        item_key("Lines Between Bars", BarLines).ticked(set.bar_lines),
        item_key("Lines Between Octaves", OctaveLines).ticked(set.octave_lines),
        item_key("Paler When Quiet", Paler).ticked(set.show_loudness),
        more_key("Written on the Notes", names),
        more_key("Theme", themes.collect()),
        more_key("Wallpaper", papers.collect()),
        Entry::Line,
        item_key("Sidebar", Sidebar).ticked(set.sidebar).when(!playing),
        item_key("Hide Top Bar While Playing", HideBar).ticked(set.focus),
        Entry::Line,
        Entry::System(System::FullScreen(app.full_screen)),
    ];

    let mut go = vec![
        item_key("Home", Home).key(Key::of('0')).when(playing || app.is_away()),
        item_key("Piano", Command::Place(Room::Piano)).ticked(app.place == Some(Room::Piano)),
        item_key("Studio", Command::Place(Room::Studio)).ticked(app.place == Some(Room::Studio)),
    ];
    if !app.library.pieces.is_empty() {
        go.push(Entry::Line);
        go.extend(app.library.recent().into_iter().take(PIECES).map(|p| item_with(p.display_title(), &p.title, Piece(p.id.clone())).ticked(playing && p.id == app.song.piece_id)));
    }

    let mut practice = vec![
        (if app.is_playing() { item_key("Pause", Play) } else { item_key("Play", Play) }).key(Key::of('p')),
        item_key("Back to the Beginning", Beginning).key(Key::of(LEFT)).when(playing || studio.is_some()),
        item_key("Faster", Faster).key(Key::of(UP)).when(set.tempo < 1.5 && studio.is_none()),
        item_key("Slower", Slower).key(Key::of(DOWN)).when(set.tempo > 0.25 && studio.is_none()),
        Entry::Line,
    ];
    practice.extend([
        item_key("Watch", Mode(PracticeMode::Watch)).ticked(set.practice_mode == PracticeMode::Watch),
        item_key("Melody", Mode(PracticeMode::Melody)).ticked(set.practice_mode == PracticeMode::Melody),
        item_key("Rhythm", Mode(PracticeMode::Rhythm)).ticked(set.practice_mode == PracticeMode::Rhythm),
        item_key("Recital", Mode(PracticeMode::Recital)).ticked(set.practice_mode == PracticeMode::Recital),
    ]);
    practice.push(Entry::Line);
    practice.extend([
        item_key("Both Hands", Hands(HandChoice::Both)).ticked(set.hand_choice == HandChoice::Both),
        item_key("Left Hand", Hands(HandChoice::Left)).ticked(set.hand_choice == HandChoice::Left),
        item_key("Right Hand", Hands(HandChoice::Right)).ticked(set.hand_choice == HandChoice::Right),
    ]);
    practice.extend([
        Entry::Line,
        item_key("Loop from Here", LoopFrom).key(Key::of('[')).when(playing),
        item_key("Loop to Here", LoopTo).key(Key::of(']')).when(playing),
        item_key("End the Loop", EndLoop).when(playing && app.loop_region().is_some()),
        if studio.is_none() { item_key("Mark This Moment", Bookmark).key(Key::of('d')).when(playing) } else { item_key("Mark This Moment", Bookmark).when(false) },
        Entry::Line,
        (if app.is_recording() || app.studio.recording.is_some() { item_key("Stop Recording", Record) } else { item_key("Record Yourself", Record) }).key(Key::of('r')).when(playing || studio.is_some()),
        item_key("Your Recordings", Recordings).when(!here(app).is_empty()),
        Entry::Line,
        item_key("Metronome", Metronome).ticked(set.metronome),
        item_key("Count a Bar In", CountIn).ticked(set.count_in),
        item_key("Cover Mode", CoverMode).ticked(set.cover),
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
        more_key("Turned On", switches.map(|e| item(&e.name, Switch(e.id.clone())).ticked(app.host.is_running(&e.id))).collect()),
        Entry::Line,
        item_key("All Extensions", Extensions),
        item_key("Add an Extension…", AddExtension),
        item_key("Make an Extension", MakeExtension),
    ]);

    let window = vec![Entry::System(System::Minimize), Entry::System(System::Zoom), Entry::Line, Entry::System(System::Front)];
    let help = vec![item_key("Keyboard Shortcuts", SettingsAt(Tab::Shortcuts)), item_key("Playing on This Keyboard", SettingsAt(Tab::Keyboard)), item_key("Making Extensions", MakeExtension), item_key("Show Your Files", Files)];
    let mut all = vec![
        menu("utakey", "Utakey", ours),
        menu("file", say("File"), file),
        menu("edit", say("Edit"), edit),
        menu("view", say("View"), view),
        menu("go", say("Go"), go),
        menu("practice", say("Practice"), practice),
        menu("extensions", say("Extensions"), extensions),
        menu("window", say("Window"), window),
        menu("help", say("Help"), help),
    ];
    // a card in front of everything wants its answer first
    if cards::showing(app) {
        all.iter_mut().for_each(|menu| menu.lines.iter_mut().for_each(asleep));
    }
    all
}

/// a line of the menus, and the names of the menus it is in. These are the
/// stable English names extensions and assistants ask for, not the translated
/// names drawn in the menu itself.
pub struct Listed {
    pub place: String,
    pub name: String,
    pub does: Command,
    pub ticked: bool,
    pub on: bool,
}

/// the stable English name of a menu in the bar
fn menu_machine(menu: &Menu) -> &str {
    match menu.id.as_str() {
        "utakey" => "Utakey",
        "file" => "File",
        "edit" => "Edit",
        "view" => "View",
        "go" => "Go",
        "practice" => "Practice",
        "extensions" => "Extensions",
        "window" => "Window",
        "help" => "Help",
        _ => &menu.name,
    }
}

/// everything there is to choose in the menus, and what only has a key or a
/// button elsewhere
pub fn listed(menus: &[Menu], app: &App) -> Vec<Listed> {
    fn gather(lines: &[Entry], place: &str, into: &mut Vec<Listed>) {
        for line in lines {
            match line {
                Entry::Item { machine, does, ticked, on, .. } => into.push(Listed { place: place.into(), name: machine.clone(), does: does.clone(), ticked: *ticked, on: *on }),
                Entry::More { machine, lines, .. } => gather(lines, &format!("{place} > {machine}"), into),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    menus.iter().for_each(|menu| gather(&menu.lines, menu_machine(menu), &mut out));
    out.push(Listed { place: "View".into(), name: "Full Screen".into(), does: Command::FullScreen, ticked: app.full_screen, on: true });
    out.extend(Tab::ALL.map(|tab| Listed { place: "Settings".into(), name: tab.machine_name().into(), does: Command::SettingsAt(tab), ticked: false, on: !cards::showing(app) }));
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

/// what a line of a menu does, and the keys for it
pub type WithKeys = (String, Vec<String>);

/// The keys of the menus, menu by menu: what each does, and what to press.
pub fn shortcuts(menus: &[Menu]) -> Vec<(String, Vec<WithKeys>)> {
    fn gather(lines: &[Entry], into: &mut Vec<(String, Vec<String>)>) {
        for line in lines {
            match line {
                Entry::Item { name, does, key: Some(key), .. } => into.push((always(name, does), key.caps())),
                Entry::More { lines, .. } => gather(lines, into),
                // these only have keys where there is a menu bar
                Entry::System(what) if cfg!(target_os = "macos") => {
                    let (name, key) = match what {
                        System::Hide => (say("Hide Utakey"), Key::of('h')),
                        System::Quit => (say("Quit"), Key::of('q')),
                        System::Close => (say("Close the window"), Key::of('w')),
                        System::Minimize => (say("Put the window in the Dock"), Key::of('m')),
                        System::FullScreen(_) => (say("Fill the screen"), Key { control: true, ..Key::of('f') }),
                        _ => continue,
                    };
                    into.push((name.into(), key.caps()));
                }
                _ => {}
            }
        }
    }
    let of = |menu: &Menu| {
        let mut keys = Vec::new();
        gather(&menu.lines, &mut keys);
        (menu.name.clone(), keys)
    };
    menus.iter().map(of).filter(|(_, keys)| !keys.is_empty()).collect()
}

/// What a line does whatever is going on: its name may be about right now.
fn always(name: &str, does: &Command) -> String {
    match does {
        Command::Undo => say("Undo").into(),
        Command::Redo => say("Redo").into(),
        Command::Play => say("Play and pause").into(),
        Command::Record => say("Record yourself, and stop").into(),
        Command::Find => say("Find a piece, or a setting in Settings").into(),
        _ => name.trim_end_matches('…').into(),
    }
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
            let files = choose_music(app);
            cards::open(app, files);
        }
        Command::Progress => app.card = Some(Card::Progress(here)),
        Command::Rename if app.is_lent() => {
            if let Some((song, title)) = app.work().map(|w| (w.id.clone(), w.song().title.clone())) {
                app.card = Some(Card::NameSong { song, title });
                ui.type_in("rename-title");
            }
        }
        Command::Rename => {
            if let Some(piece) = app.library.piece(&here) {
                app.card = Some(Card::Rename { piece: here, title: piece.display_title(), composer: piece.display_subtitle().to_string() });
                ui.type_in("rename-title");
            }
        }
        Command::Undo if app.is_lent() && app.notice().and_then(|told| told.reply.undoes()).is_none() => app.studio_step(false),
        Command::Undo => app.answer_notice(),
        Command::Redo => app.studio_step(true),
        Command::Cut | Command::Copy | Command::Paste if !ui.typing() => app.edit_song(&command),
        Command::SelectAll | Command::Duplicate | Command::Delete => app.edit_song(&command),
        Command::SavePattern => {
            app.settings.studio_panel = true;
            app.save_bars();
        }
        Command::Cut => ui.copy(true),
        Command::Copy => ui.copy(false),
        Command::Paste => ui.paste(),
        Command::StudioSong => {
            pane.close();
            app.new_song();
        }
        Command::KeepPlaying => {
            pane.close();
            app.keep_playing();
        }
        Command::ToStudio => {
            pane.close();
            app.or_say(|app| app.piece_to_song(&here).map(|_| ()));
        }
        Command::ExportMidi | Command::ExportSound => {
            let Some(title) = app.work().map(|w| w.song().title.clone()) else { return };
            let (end, kind) = if command == Command::ExportMidi { ("mid", say("MIDI")) } else { ("wav", say("WAV")) };
            let ask = rfd::FileDialog::new().add_filter(kind, &[end]).set_file_name(format!("{}.{end}", title.replace(['/', ':', '\\'], "-")));
            let Some(to) = ask.set_title(say("Where should it go?")).save_file() else { return };
            app.or_say(|app| if end == "mid" { app.song_to_midi(&to) } else { app.song_to_sound(&to) });
        }
        Command::ToPieces => app.or_say(|app| app.song_to_piece().map(|_| ())),
        // in Settings it is a setting that is looked for
        Command::Find if pane.is_open() => pane.seek(ui),
        Command::Find => {
            if app.screen == Screen::Player {
                app.go_home();
            }
            app.show_pieces();
            ui.type_in("search");
        }
        Command::Home => {
            pane.close();
            app.show_pieces();
            app.go_home();
        }
        Command::Place(place) => {
            pane.close();
            app.show_place(place);
        }
        Command::Theme(id) => app.choose_theme(&id),
        Command::Piece(id) => {
            if app.screen == Screen::Library || id != app.song.piece_id {
                app.open_or_say(&id);
            }
        }
        Command::FullScreen => app.toggle_full_screen(),
        Command::Play => {
            if app.screen == Screen::Library && !app.is_lent() {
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
            app.say(crate::say!("Speed {percent}%", percent = crate::i18n::fixed(app.settings.tempo * 100.0, 0)));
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
            app.say(say("This moment is marked"));
        }
        Command::Record => app.toggle_recording(),
        Command::Recordings => app.card = Some(Card::takes(&here)),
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
        Command::NewSong => app.card = Some(Card::NewSong),
        Command::Exercises => app.card = Some(Card::Exercise(app.exercise)),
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
        | Command::CoverMode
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
                Command::CoverMode => set.cover ^= true,
                Command::Wallpaper(id) => app.choose_wallpaper(&id),
                _ => {}
            }
            app.set_metronome(app.settings.metronome);
            app.look_changed();
            app.unsaved = true;
        }
    }
}

/// as the lines of a menu are written
fn title_case(words: &str) -> String {
    let small = ["a", "an", "the", "in", "off", "of", "to"];
    let big = |word: &str| word[..1].to_uppercase() + &word[1..];
    words.split(' ').map(|word| if small.contains(&word) || !word.is_ascii() || word.is_empty() { word.into() } else { big(word) }).collect::<Vec<_>>().join(" ")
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

    #[test]
    fn a_key_is_written_as_it_is_pressed() {
        let lines = vec![item("Undo Move Notes", Command::Undo).key(Key::of('z')), item("Home", Command::Home), more("More", vec![item("Again…", Command::Redo).key(Key::shift('z')), item("Open…", Command::Open).key(Key::of(UP))])];
        let command = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
        let all = shortcuts(&[Menu { id: "edit".into(), name: "Edit".into(), lines }, Menu { id: "none".into(), name: "None".into(), lines: vec![] }]);
        assert_eq!(all.len(), 1);
        let written: Vec<String> = all[0].1.iter().map(|(name, caps)| format!("{name}: {}", caps.join(" "))).collect();
        assert_eq!(written, [format!("Undo: {command} Z"), format!("Redo: Shift {command} Z"), format!("Open: {command} Up")]);
    }
}
