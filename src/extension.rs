//! Extensions: finding them, installing them, and what their manifests say.
//!
//! An extension is a folder holding an `extension.toml`, usually passed on as
//! one `.utaext` file (see `utaext.rs`). Two kinds:
//!
//!   * **pack**: only data. Wallpapers, colour pairs, piano sounds, pieces and
//!     playing patterns.
//!     (`theme-pack` is its older name.)
//!   * **integration**: a program of its own that follows the player and can
//!     steer it. It runs only once you have turned it on; `host.rs` runs it.
//!     It can bring all that a pack can as well.
//!
//! There are three places they come from: the config directory, where the ones
//! you add are kept; the app itself, which brings a few; and any folder you
//! are writing one in. `examples/README.md` says how to write one.

use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;

use macroquad::prelude::Color;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::i18n::say;
use crate::fields::Field;
use crate::store;
use crate::studio::patterns::Pattern;
use crate::registry::{hex_color, ColorPair, ColorPairDef, HandColours, PieceOffer, PieceSource, Registry, SoundDef, SoundSource, ThemeDef, WallpaperDef, WallpaperSource};
use crate::render::palette::Palette;
use crate::render::theme::Colours;
use crate::utaext::{is_utaext, let_run, unpack};

#[derive(Deserialize)]
struct Manifest {
    extension: ExtensionInfo,
    #[serde(default)]
    wallpapers: Vec<WallpaperEntry>,
    #[serde(default)]
    color_pairs: Vec<ColorPairEntry>,
    #[serde(default)]
    themes: Vec<ThemeEntry>,
    #[serde(default)]
    sounds: Vec<SoundEntry>,
    #[serde(default)]
    pieces: Vec<PieceFile>,
    #[serde(default)]
    patterns: Vec<PatternFile>,
    integration: Option<IntegrationInfo>,
    #[serde(default)]
    actions: Vec<Action>,
    #[serde(default)]
    settings: Vec<Field>,
}

#[derive(Deserialize)]
struct ExtensionInfo {
    id: String,
    name: String,
    #[serde(default)]
    version: String,
    /// "pack" or "integration"
    kind: String,
    /// what it is for, in a sentence
    #[serde(default)]
    description: String,
    #[serde(default)]
    author: String,
    /// a small square picture
    #[serde(default)]
    icon: Option<String>,
    /// the colour it has where extensions are listed
    #[serde(alias = "color")]
    colour: Option<String>,
    /// larger ones that show what it does
    #[serde(default)]
    pictures: Vec<String>,
}

#[derive(Deserialize)]
struct ThemeEntry {
    name: String,
    #[serde(flatten)]
    colours: Colours,
}

#[derive(Deserialize)]
struct WallpaperEntry {
    name: String,
    file: String,
    /// the darkest shade, to darken the picture with
    ink: Option<String>,
    left: Option<String>,
    right: Option<String>,
    /// how much to darken it to begin with, 0..0.8
    darken: Option<f32>,
}

#[derive(Deserialize)]
struct ColorPairEntry {
    name: String,
    left: String,
    right: String,
}

/// a SoundFont to play everything with
#[derive(Deserialize)]
struct SoundEntry {
    name: String,
    file: String,
}

#[derive(Deserialize)]
struct PieceFile {
    title: String,
    #[serde(default)]
    composer: String,
    file: String,
}

/// a few bars for the Studio to play over other chords
#[derive(Deserialize)]
struct PatternFile {
    name: String,
    /// what it is listed under
    #[serde(default)]
    group: String,
    /// a MIDI file
    file: String,
    /// what chord it is played over, if it is one; otherwise they are heard in
    /// the notes
    #[serde(default)]
    chord: Option<String>,
}

#[derive(Deserialize)]
struct IntegrationInfo {
    engine: String,
    entry: String,
    #[serde(default)]
    capabilities: Vec<String>,
}

/// something you can ask an integration to do. The player draws the button and
/// the choices, and passes on what you picked
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Action {
    pub id: String,
    /// on the button that opens it
    pub label: String,
    /// "piece" if it is something done with a piece, "player" if it belongs in
    /// the menu of the player
    #[serde(default)]
    pub about: String,
    /// a small button for it in the top row of the player
    #[serde(default)]
    pub bar: bool,
    /// on that button; see `Icon::called`
    #[serde(default)]
    pub icon: String,
    /// a letter that does it, together with Shift and Command, or Control
    #[serde(default)]
    pub shortcut: String,
    /// a sentence on the card
    #[serde(default)]
    pub hint: String,
    /// on the button that starts it
    #[serde(default)]
    pub button: String,
    /// how the names of the files end that it is done with, like "mp3". One
    /// dropped on the window comes on its card, unless the player itself has
    /// a use for it
    #[serde(default)]
    pub takes: Vec<String>,
    #[serde(default)]
    pub choices: Vec<Field>,
}

impl Action {
    pub fn is_for_a_piece(&self) -> bool {
        self.about == "piece"
    }

    pub fn is_for_the_player(&self) -> bool {
        self.about == "player"
    }

    /// is this a file for it?
    pub fn takes(&self, path: &Path) -> bool {
        path.extension().is_some_and(|end| self.takes.iter().any(|t| end.eq_ignore_ascii_case(t)))
    }

    pub fn shortcut(&self) -> Option<char> {
        self.shortcut.chars().next().map(|c| c.to_ascii_uppercase())
    }
}

/// something an integration may ask for
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Capability {
    Events,
    Notes,
    Control,
    ReadLibrary,
    ReadScore,
    AddPieces,
    Look,
    Film,
    Keys,
    Panel,
    Mark,
    Sound,
    ReadSongs,
    ChangeSongs,
    Everything,
}

impl Capability {
    /// as they are listed for you, the one that covers the most first
    pub const ALL: [Capability; 15] = [
        Capability::Everything,
        Capability::Events,
        Capability::Notes,
        Capability::Control,
        Capability::ReadLibrary,
        Capability::ReadScore,
        Capability::AddPieces,
        Capability::Look,
        Capability::Film,
        Capability::Keys,
        Capability::Panel,
        Capability::Mark,
        Capability::Sound,
        Capability::ReadSongs,
        Capability::ChangeSongs,
    ];

    /// its name in the manifest
    pub fn key(self) -> &'static str {
        match self {
            Capability::Events => "events.subscribe",
            Capability::Notes => "events.notes",
            Capability::Control => "player.control",
            Capability::ReadLibrary => "library.read",
            Capability::ReadScore => "score.read",
            Capability::AddPieces => "library.add",
            Capability::Look => "look.change",
            Capability::Film => "video.frames",
            Capability::Keys => "events.keys",
            Capability::Panel => "panel.show",
            Capability::Mark => "music.mark",
            Capability::Sound => "sound.play",
            Capability::ReadSongs => "studio.read",
            Capability::ChangeSongs => "studio.change",
            Capability::Everything => "app.control",
        }
    }

    /// Was it there before the app began to write down what you agreed to? An
    /// extension that was on by then was asked about all of those.
    fn was_there_before(self) -> bool {
        !matches!(self, Capability::Everything | Capability::ReadSongs | Capability::ChangeSongs)
    }

    /// May somebody who was allowed these do it? One that may use everything
    /// may use the Studio.
    pub fn is_among(self, granted: &[Capability]) -> bool {
        granted.contains(&self) || matches!(self, Capability::ReadSongs | Capability::ChangeSongs) && granted.contains(&Capability::Everything)
    }

    /// what it means for you
    pub fn meaning(self) -> &'static str {
        match self {
            Capability::Events => say("Know when music starts, stops and is graded"),
            Capability::Notes => say("Follow every note as it sounds"),
            Capability::Control => say("Play, pause, open pieces and set up practice"),
            Capability::ReadLibrary => say("See your pieces and practice history"),
            Capability::ReadScore => say("Read the notes of your pieces"),
            Capability::AddPieces => say("Add pieces to your library"),
            Capability::Look => say("Change how the app looks and hide parts of it"),
            Capability::Film => say("Film your pieces, picture and sound"),
            Capability::Keys => say("Hear which keys you play"),
            Capability::Panel => say("Show a panel or a page of its own"),
            Capability::Mark => say("Write and draw on the music and light up keys"),
            Capability::Sound => say("Play notes of its own"),
            Capability::ReadSongs => say("Read the songs in your Studio"),
            Capability::ChangeSongs => say("Write in the songs in your Studio"),
            Capability::Everything => say("Use everything in the app that you can use"),
        }
    }
}

/// the program behind an integration
#[derive(Clone)]
pub struct Program {
    pub entry: PathBuf,
    pub capabilities: Vec<Capability>,
    /// it says that it uses the internet
    pub online: bool,
}

/// how using the internet is called in a manifest
const NETWORK: &str = "network";

impl Program {
    /// everything you agree to by turning it on
    pub fn wants(&self) -> Vec<String> {
        let network = self.online.then_some(NETWORK);
        self.capabilities.iter().map(|c| c.key()).chain(network).map(String::from).collect()
    }

    /// Does it want more than what you agreed to, now that it has been
    /// updated? `None` is from before that was written down.
    pub fn wants_more(&self, agreed: Option<&Vec<String>>) -> bool {
        match agreed {
            Some(agreed) => self.wants().iter().any(|want| !agreed.contains(want)),
            None => self.capabilities.iter().any(|c| !c.was_there_before()),
        }
    }
}

/// where an extension was found
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Source {
    /// you added it, and the app keeps it
    #[default]
    Added,
    /// it came with the app
    Shipped,
    /// a folder somebody is writing it in, used where it lies
    Folder,
}

#[derive(Clone, Default)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub icon: Option<PathBuf>,
    /// its own colour, if it chose one; see `tint`
    pub colour: Option<Color>,
    /// what it looks like at work, for its page
    pub pictures: Vec<PathBuf>,
    pub folder: PathBuf,
    pub source: Source,
    /// what it brings, in a few words
    pub brings: String,
    pub program: Option<Program>,
    pub actions: Vec<Action>,
    /// what can be set about it
    pub settings: Vec<Field>,
    /// whatever in it couldn't be used, and why
    pub problems: Vec<String>,
}

/// where what is set is kept: under `action` among the choices of one, and
/// under nothing for a setting
pub fn kept_as(extension: &str, action: &str, field: &str) -> String {
    format!("{extension}/{action}/{field}")
}

/// for those that didn't choose a colour
const TINTS: [&str; 7] = ["#7c5cff", "#f5821f", "#2f7bff", "#17ae62", "#ec4686", "#0fa3b8", "#e5484d"];

impl Extension {
    /// The colour it has where extensions are listed: its own, or else one that
    /// goes with its id and so stays the same.
    pub fn tint(&self) -> Color {
        let sum = self.id.bytes().fold(7u32, |sum, b| sum.wrapping_mul(31).wrapping_add(b as u32));
        let given = || hex_color(TINTS[sum as usize % TINTS.len()]);
        self.colour.or_else(given).unwrap_or(macroquad::prelude::GRAY)
    }

    /// everything that can be set about it, as it is set now
    pub fn set_to(&self, kept: &std::collections::BTreeMap<String, Value>) -> Map<String, Value> {
        self.settings.iter().map(|f| (f.id.clone(), f.value(kept.get(&kept_as(&self.id, "", &f.id))))).collect()
    }

    /// when anything in its folder last changed
    pub fn changed(&self) -> Option<std::time::SystemTime> {
        fn newest(dir: &Path, deep: u8, seen: &mut usize) -> Option<std::time::SystemTime> {
            let mut last = None;
            for entry in std::fs::read_dir(dir).ok()?.flatten() {
                *seen += 1;
                let name = entry.file_name();
                // what python leaves behind is not a change of anyone's
                if *seen > 500 || name.to_string_lossy().starts_with('.') || name == "__pycache__" {
                    continue;
                }
                let Ok(about) = entry.metadata() else { continue };
                last = last.max(if about.is_dir() && deep > 0 { newest(&entry.path(), deep - 1, seen) } else { about.modified().ok() });
            }
            last
        }
        newest(&self.folder, 3, &mut 0)
    }
}

/// the app's folder among those of other apps
const FOLDER: &str = "Utakey";

/// Point a saved path at the copy the app keeps in `dir`. The whole path is
/// saved, and it changes when the app's folder does.
pub fn follow(path: &mut PathBuf, dir: &Path) {
    if let Some(here) = path.file_name().map(|name| dir.join(name)).filter(|here| here.is_file()) {
        *path = here;
    }
}

/// The user's config directory for the app, created if missing.
pub fn config_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    // no test ever touches what is really yours
    let base = if cfg!(test) {
        std::env::temp_dir().join(format!("utakey-tests-{}", std::process::id()))
    } else if cfg!(target_os = "macos") {
        std::env::var("HOME").map(|h| Path::new(&h).join("Library/Application Support")).unwrap_or_else(|_| PathBuf::from("."))
    } else if cfg!(target_os = "windows") {
        std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."))
    } else {
        std::env::var("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|_| {
            std::env::var("HOME").map(|h| Path::new(&h).join(".config")).unwrap_or_else(|_| PathBuf::from("."))
        })
    };
    // decided once, so that it can't change while the app is open
    let dir = DIR.get_or_init(|| base.join(FOLDER)).clone();
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// where installed extensions are kept, created if missing
pub fn extensions_dir() -> PathBuf {
    let dir = config_dir().join("extensions");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// An extension keeps what it likes in a folder of its own, which stays when
/// the extension is updated. Created if missing.
pub fn data_dir(id: &str) -> PathBuf {
    let dir = config_dir().join("extension-data").join(id);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// all that an extension may keep by name
const MOST_KEPT: usize = 1 << 20;

fn kept_in(id: &str) -> PathBuf {
    data_dir(id).join("saved.json")
}

/// keep something for an extension under a name; `null` forgets it
pub fn keep(id: &str, key: &str, value: Value) -> Result<(), String> {
    let mut all: Map<String, Value> = store::load(&kept_in(id));
    if value.is_null() {
        all.remove(key);
    } else {
        all.insert(key.to_string(), value);
    }
    if serde_json::to_string(&all).map_or(0, |text| text.len()) > MOST_KEPT {
        return Err(say("an extension may keep up to a megabyte this way. It has a folder of its own for more").into());
    }
    store::save(&kept_in(id), &all);
    Ok(())
}

pub fn kept(id: &str, key: &str) -> Value {
    store::load::<Map<String, Value>>(&kept_in(id)).remove(key).unwrap_or(Value::Null)
}

/// what a new extension starts out with
const STARTER: [(&str, &str); 4] = [
    ("extension.toml", include_str!("../examples/starter/extension.toml")),
    ("main.py", include_str!("../examples/starter/main.py")),
    ("utakey.py", include_str!("../examples/starter/utakey.py")),
    ("GUIDE.md", include_str!("../examples/README.md")),
];

/// Write the beginnings of an extension into a new folder, named after it.
pub fn make(folder: &Path) -> Result<(), String> {
    let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if std::fs::read_dir(folder).is_ok_and(|mut inside| inside.next().is_some()) {
        return Err(crate::say!("There is already something in “{name}”. Choose a new folder", name = name));
    }
    let id: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let id = id.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    let mut id = if id.is_empty() { "my-extension".to_string() } else { id };
    // Letters an id can't have would leave unlike names alike
    if name.chars().any(|c| !c.is_ascii() && c.is_alphanumeric()) {
        let mark = name.bytes().fold(0x811c_9dc5_u32, |mark, byte| (mark ^ u32::from(byte)).wrapping_mul(0x0100_0193));
        id = format!("{id}-{mark:08x}");
    }
    let failed = |e: std::io::Error| crate::say!("“{name}” couldn't be made: {error}", name = name, error = e);
    std::fs::create_dir_all(folder).map_err(failed)?;
    for (file, text) in STARTER {
        // the name goes between quotes there
        let text = text.replace("starter-id", &id).replace("Starter Name", &name.replace(['"', '\\'], ""));
        let path = folder.join(file);
        std::fs::write(&path, text).map_err(failed)?;
        #[cfg(unix)]
        if file == "main.py" {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).map_err(failed)?;
        }
    }
    Ok(())
}

/// the folders the app itself brings: beside the program, or among the
/// resources of a Mac app
fn shipped() -> Vec<PathBuf> {
    if let Some(told) = std::env::var_os("UTAKEY_SHIPPED") {
        return vec![PathBuf::from(told)];
    }
    let Some(home) = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_path_buf())) else { return Vec::new() };
    let resources = home.parent().map(|contents| contents.join("Resources/extensions"));
    resources.into_iter().chain([home.join("extensions")]).collect()
}

/// where the licences of what is in the app are, if they came with it
pub fn licences() -> Option<PathBuf> {
    let beside = shipped().into_iter().filter_map(|extensions| Some(extensions.parent()?.join("licences")));
    // where the code is, but only while it is being written: that path has the
    // name of somebody's home folder in it
    #[cfg(debug_assertions)]
    let beside = beside.chain([Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/licenses")]);
    beside.into_iter().find(|folder| folder.is_dir())
}

/// Read every extension there is and register what they bring. `folders` are
/// the ones being written, which come before a copy of the same.
pub fn load_extensions(registry: &mut Registry, folders: &[PathBuf]) -> Vec<Extension> {
    let inside = |place: &Path| {
        let mut folders: Vec<PathBuf> = std::fs::read_dir(place).into_iter().flatten().flatten().map(|e| e.path()).collect();
        folders.sort();
        // a leading dot marks one being installed, or the copy it replaced
        folders.retain(|f| !f.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')));
        folders
    };
    let mut found: Vec<(Source, PathBuf)> = folders.iter().map(|f| (Source::Folder, f.clone())).collect();
    found.extend(inside(&extensions_dir()).into_iter().map(|f| (Source::Added, f)));
    found.extend(shipped().iter().flat_map(|place| inside(place)).map(|f| (Source::Shipped, f)));

    let mut out: Vec<Extension> = Vec::new();
    for (source, folder) in found {
        if !folder.join("extension.toml").is_file() {
            continue;
        }
        // yours stands in for the one that came with the app, and the one
        // being written for both
        let known = read_manifest(&folder).ok().and_then(|m| out.iter().position(|e| e.id == m.extension.id));
        if known.is_some_and(|i| out[i].source != source) {
            continue;
        }
        let mut extension = if known.is_some() { load_one(&folder, &mut Registry::with_builtins()) } else { load_one(&folder, registry) };
        if known.is_some() {
            extension.problems = vec![crate::say!("another extension is already called “{id}”", id = extension.id)];
            extension.program = None;
        }
        extension.source = source;
        out.push(extension);
    }
    out
}

/// is there an extension in this folder, and what is it called?
pub fn id_in(folder: &Path) -> Result<String, String> {
    read_manifest(folder).map(|m| m.extension.id)
}

fn read_manifest(folder: &Path) -> Result<Manifest, String> {
    let text = std::fs::read_to_string(folder.join("extension.toml")).map_err(|_| say("it has no extension.toml").to_string())?;
    let manifest: Manifest = toml::from_str(&text).map_err(|e| crate::say!("extension.toml can't be read: {error}", error = e.message()))?;
    let id = &manifest.extension.id;
    // these two mark what belongs to the app itself and to you
    let taken = ["builtin", "user"].contains(&id.as_str());
    let fine = !taken && !id.is_empty() && id.len() <= 64 && !id.starts_with('.') && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.".contains(c));
    if !fine {
        return Err(say("its id must be made of lowercase letters, digits and dashes").into());
    }
    Ok(manifest)
}

/// The program the manifest names. On Windows its name ends in .exe, which the
/// manifest needn't say
fn own_program(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let ending = if cfg!(windows) && !folder.join(name).is_file() { ".exe" } else { "" };
    own_file(folder, &format!("{name}{ending}"))
}

/// A file the manifest names. It has to be inside the extension's own folder.
fn own_file(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let inside = Path::new(name).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    let file = folder.join(name);
    if !inside {
        Err(crate::say!("“{name}” is outside its folder", name = name))
    } else if !file.is_file() {
        Err(crate::say!("“{name}” is missing", name = name))
    } else {
        Ok(file)
    }
}

fn load_one(folder: &Path, registry: &mut Registry) -> Extension {
    let mut out = Extension {
        id: folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        folder: folder.to_path_buf(),
        ..Default::default()
    };
    out.name = out.id.clone();
    let manifest = match read_manifest(folder) {
        Ok(manifest) => manifest,
        Err(why) => {
            out.problems.push(why);
            return out;
        }
    };
    let info = manifest.extension;
    (out.id, out.name, out.version) = (info.id, info.name, info.version);
    let tidy = |text: String, most: usize| text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect::<String>();
    (out.description, out.author) = (tidy(info.description, 240), tidy(info.author, 60));
    if let Some(icon) = info.icon {
        match own_file(folder, &icon) {
            Ok(file) => out.icon = Some(file),
            Err(why) => out.problems.push(why),
        }
    }
    if let Some(colour) = info.colour {
        out.colour = hex_color(&colour);
        if out.colour.is_none() {
            out.problems.push(crate::say!("“{colour}” isn't a colour like #ff9c7d", colour = colour));
        }
    }
    if info.pictures.len() > PICTURES {
        out.problems.push(crate::say!("only the first {count} of its pictures are shown", count = PICTURES));
    }
    for picture in info.pictures.iter().take(PICTURES) {
        match own_file(folder, picture) {
            Ok(file) => out.pictures.push(file),
            Err(why) => out.problems.push(why),
        }
    }
    let shows_itself = !out.pictures.is_empty();

    // ---- what it brings ----
    let (mut themes, mut wallpapers, mut pairs, mut sounds, mut pieces, mut patterns) = (0, 0, 0, 0, 0, 0);
    for t in manifest.themes {
        match t.colours.theme() {
            Ok(theme) => {
                registry.add_theme(ThemeDef { id: content_id(&out.id, &t.name), name: t.name, theme, origin: out.id.clone() });
                themes += 1;
            }
            Err(why) => out.problems.push(crate::say!("the theme “{name}”: {problem}", name = t.name, problem = why)),
        }
    }
    for w in manifest.wallpapers {
        match read_wallpaper(folder, &out.id, &w) {
            Ok(def) => {
                // a wallpaper is a picture of what it is
                if let (false, true, WallpaperSource::Picture(file)) = (shows_itself, out.pictures.len() < PICTURES, &def.source) {
                    out.pictures.push(file.clone());
                }
                registry.add_wallpaper(def);
                wallpapers += 1;
            }
            Err(why) => out.problems.push(why),
        }
    }
    for c in manifest.color_pairs {
        match (hex_color(&c.left), hex_color(&c.right)) {
            (Some(left), Some(right)) => {
                registry.add_color_pair(ColorPairDef {
                    id: content_id(&out.id, &c.name),
                    name: c.name,
                    colours: HandColours::Pair(ColorPair { left, right }),
                    origin: out.id.clone(),
                });
                pairs += 1;
            }
            _ => out.problems.push(crate::say!("the colours of “{name}” must look like #ff9c7d", name = c.name)),
        }
    }
    for s in manifest.sounds {
        match own_file(folder, &s.file) {
            Ok(file) => {
                registry.add_sound(SoundDef { id: content_id(&out.id, &s.name), name: s.name, source: SoundSource::File(file), origin: out.id.clone() });
                sounds += 1;
            }
            Err(why) => out.problems.push(why),
        }
    }
    for p in manifest.pieces {
        match own_file(folder, &p.file).and_then(|file| PieceOffer::new(&p.title, &p.composer, PieceSource::File(file), &out.id)) {
            Ok(offer) => {
                registry.pieces.push(offer);
                pieces += 1;
            }
            Err(why) => out.problems.push(why),
        }
    }
    for p in manifest.patterns {
        let id = content_id(&out.id, &p.name);
        let group = if p.group.trim().is_empty() { &out.name } else { &p.group };
        let read = own_file(folder, &p.file).and_then(|file| std::fs::read(file).map_err(|_| crate::say!("the file of “{title}” couldn't be read", title = p.name)));
        match read.and_then(|bytes| Pattern::of_midi(&bytes, &p.name, p.chord.as_deref())) {
            Ok(pattern) => {
                registry.add_pattern(Rc::new(Pattern { id, group: tidy(group.clone(), 24), origin: out.id.clone(), ..pattern }));
                patterns += 1;
            }
            Err(why) => out.problems.push(why),
        }
    }
    let brings: Vec<String> = [
        (themes > 0).then(|| crate::say!("{n} themes", n = themes)),
        (wallpapers > 0).then(|| crate::say!("{n} wallpapers", n = wallpapers)),
        (pairs > 0).then(|| crate::say!("{n} colour pairs", n = pairs)),
        (sounds > 0).then(|| crate::say!("{n} piano sounds", n = sounds)),
        (pieces > 0).then(|| crate::say!("{n} pieces", n = pieces)),
        (patterns > 0).then(|| crate::say!("{n} playing patterns", n = patterns)),
    ]
    .into_iter()
    .flatten()
    .collect();
    out.brings = crate::i18n::series(&brings);

    match info.kind.as_str() {
        "theme-pack" | "pack" => {
            if brings.is_empty() {
                out.brings = say("Nothing in it yet").into();
            }
        }
        "integration" => match manifest.integration {
            None => out.problems.push(say("extension.toml has no [integration] part").into()),
            Some(i) if i.engine != "process" => out.problems.push(crate::say!("this version can't run “{engine}” extensions, only “process” ones", engine = i.engine)),
            Some(i) => {
                match own_program(folder, &i.entry) {
                    Ok(entry) if !can_run(&entry) => out.problems.push(crate::say!("“{entry}” isn't marked as a program that may run", entry = i.entry)),
                    Ok(entry) => {
                        let capabilities = Capability::ALL.into_iter().filter(|c| i.capabilities.iter().any(|k| k == c.key())).collect();
                        out.program = Some(Program { entry, capabilities, online: i.capabilities.iter().any(|k| k == NETWORK) });
                    }
                    Err(why) => out.problems.push(why),
                }
                for key in i.capabilities {
                    // using the network needs nothing from the player
                    if key != NETWORK && !Capability::ALL.iter().any(|c| c.key() == key) {
                        out.problems.push(crate::say!("it asks for “{capability}”, which this version doesn't offer", capability = key));
                    }
                }
                for action in manifest.actions {
                    match wrong_with(&action) {
                        None => out.actions.push(action),
                        Some(why) => out.problems.push(crate::say!("the action “{name}” {problem}", name = action.label, problem = why)),
                    }
                }
                for field in manifest.settings {
                    match field.wrong() {
                        None => out.settings.push(field),
                        Some(why) => out.problems.push(crate::say!("the setting “{name}” {problem}", name = if field.label.is_empty() { &field.id } else { &field.label }, problem = why)),
                    }
                }
            }
        },
        other => out.problems.push(crate::say!("“{kind}” isn't a kind of extension this version knows", kind = other)),
    }
    out
}

/// an action has to fit on its card
fn wrong_with(action: &Action) -> Option<&'static str> {
    let short = |text: &str| (1..=40).contains(&text.chars().count());
    if action.id.is_empty() || !short(&action.label) || action.button.chars().count() > 24 {
        Some(say("needs an id and a short label"))
    } else if action.choices.len() > 6 {
        Some(say("may have up to six choices"))
    } else if action.shortcut.len() > 1 || action.shortcut.chars().any(|c| !c.is_ascii_alphanumeric()) {
        Some(say("needs a shortcut of a single letter or digit"))
    } else if action.takes.len() > 12 || action.takes.iter().any(|t| t.is_empty() || t.len() > 8 || t.chars().any(|c| !c.is_ascii_alphanumeric())) {
        Some(say("takes up to twelve kinds of file, each a word like mp3"))
    } else {
        action.choices.iter().find_map(Field::wrong)
    }
}

/// as many as fit side by side on its page
const PICTURES: usize = 3;

fn content_id(extension: &str, name: &str) -> String {
    format!("ext.{extension}.{}", name.to_lowercase().replace(' ', "-"))
}

fn read_wallpaper(folder: &Path, extension: &str, w: &WallpaperEntry) -> Result<WallpaperDef, String> {
    let file = own_file(folder, &w.file)?;
    let mut def = WallpaperDef::picture(content_id(extension, &w.name), w.name.clone(), file, extension.to_string());
    let Palette { ground, left, right } = &mut def.palette;
    for (given, color) in [(&w.ink, ground), (&w.left, left), (&w.right, right)] {
        if let Some(given) = given {
            *color = hex_color(given).ok_or_else(|| crate::say!("the colours of “{name}” must look like #ff9c7d", name = w.name))?;
        }
    }
    if let Some(darken) = w.darken {
        def.dark = darken.clamp(0.0, 0.8);
    }
    Ok(def)
}

#[cfg(unix)]
fn can_run(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn can_run(_: &Path) -> bool {
    true
}

/// a `.utaext` file, or a folder with a manifest in it
pub fn is_extension(path: &Path) -> bool {
    is_utaext(path) || path.join("extension.toml").is_file()
}

/// Copy an extension into the app's own folder. Returns its id. One already
/// installed under that id is set aside, not deleted.
pub fn install(from: &Path) -> Result<String, String> {
    install_into(&extensions_dir(), from)
}

fn install_into(dir: &Path, from: &Path) -> Result<String, String> {
    let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if !is_utaext(from) {
        return install_folder(dir, from, &name);
    }
    let open = dir.join(".unpacking");
    let _ = std::fs::remove_dir_all(&open);
    std::fs::create_dir_all(&open).map_err(|e| crate::say!("“{name}” couldn't be opened: {error}", name = name, error = e))?;
    let done = unpack(from, &open).map_err(|why| crate::say!("“{name}” can't be added: {reason}", name = name, reason = why)).and_then(|folder| {
        // not every zip program notes down which files are programs
        if let Ok(Manifest { integration: Some(i), .. }) = read_manifest(&folder) {
            if let Ok(entry) = own_program(&folder, &i.entry) {
                let_run(&entry);
            }
        }
        install_folder(dir, &folder, &name)
    });
    let _ = std::fs::remove_dir_all(&open);
    done
}

/// Delete an extension the app keeps, and the copy it replaced.
pub fn remove(extension: &Extension) -> Result<(), String> {
    remove_from(&extensions_dir(), extension)
}


fn remove_from(dir: &Path, extension: &Extension) -> Result<(), String> {
    if extension.folder.parent() != Some(dir) {
        return Err(crate::say!("{name} isn't in the app's own folder, so it has to be deleted by hand", name = extension.name));
    }
    std::fs::remove_dir_all(&extension.folder).map_err(|e| crate::say!("{name} couldn't be removed: {error}", name = extension.name, error = e))?;
    let folder = extension.folder.file_name().unwrap_or_default().to_string_lossy();
    let _ = std::fs::remove_dir_all(dir.join(format!(".{folder}.old")));
    Ok(())
}

fn install_folder(dir: &Path, from: &Path, name: &str) -> Result<String, String> {
    let id = read_manifest(from).map_err(|why| crate::say!("“{name}” can't be added: {reason}", name = name, reason = why))?.extension.id;
    let home = dir.join(&id);
    if from.canonicalize().ok().is_some_and(|f| home.canonicalize().ok() == Some(f)) {
        return Ok(id);
    }
    let failed = |e: std::io::Error| crate::say!("“{name}” couldn't be copied: {error}", name = name, error = e);
    let (fresh, old) = (dir.join(format!(".{id}.new")), dir.join(format!(".{id}.old")));
    // both are this function's own leftovers
    for leftover in [&fresh, &old] {
        if leftover.exists() {
            std::fs::remove_dir_all(leftover).map_err(failed)?;
        }
    }
    copy_folder(from, &fresh).map_err(failed)?;
    if home.exists() {
        std::fs::rename(&home, &old).map_err(failed)?;
    }
    std::fs::rename(&fresh, &home).map_err(failed)?;
    Ok(id)
}

/// files and folders, but not links, which could lead anywhere, nor hidden ones
fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if entry.file_name().to_string_lossy().starts_with('.') || kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a folder of its own for each test, gone afterwards
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("utakey-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }

        fn write(&self, name: &str, text: &str) {
            let file = self.0.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn each_has_a_colour_and_keeps_it() {
        let folder = Folder::new("colours");
        let about = |id: &str, more: &str| format!("[extension]\nid = \"{id}\"\nname = \"A\"\nversion = \"1\"\nkind = \"pack\"\n{more}");
        folder.write("one/extension.toml", &about("one", "colour = \"#17ae62\""));
        folder.write("two/extension.toml", &about("two", ""));
        folder.write("three/extension.toml", &about("three", "colour = \"leaf\""));
        let read = |name: &str| load_one(&folder.0.join(name), &mut Registry::with_builtins());
        let (one, two, three) = (read("one"), read("two"), read("three"));
        assert_eq!(Some(one.tint()), hex_color("#17ae62"));
        // one is chosen by its id for those without, the same each time
        assert_eq!(two.tint(), read("two").tint());
        assert!(TINTS.iter().all(|tint| hex_color(tint).is_some()));
        assert!(three.problems.iter().any(|p| p.contains("leaf")), "{:?}", three.problems);
    }

    #[test]
    fn a_saved_path_follows_the_app_s_folder() {
        let folder = Folder::new("moved");
        folder.write("pieces/a.mid", "a");
        let (old, new) = (Path::new("/somewhere/else/pieces"), folder.0.join("pieces"));
        let mut path = old.join("a.mid");
        follow(&mut path, &new);
        assert_eq!(path, new.join("a.mid"));
        // one that isn't there stays as it was
        let mut lost = old.join("b.mid");
        follow(&mut lost, &new);
        assert_eq!(lost, old.join("b.mid"));
    }

    fn load(folder: &Folder) -> (Extension, Registry) {
        let mut registry = Registry::with_builtins();
        (load_one(&folder.0, &mut registry), registry)
    }

    #[test]
    fn a_pack_brings_themes_that_can_be_read() {
        let folder = Folder::new("themes");
        folder.write("extension.toml", "[extension]\nid='x'\nname='X'\nkind='pack'\n[[themes]]\nname='Night'\npage='#101014'\n[[themes]]\nname='Fog'\npage='#808080'\nink='#909090'");
        let (extension, registry) = load(&folder);
        let brought: Vec<_> = registry.themes.iter().filter(|t| t.origin == "x").collect();
        assert!(brought.len() == 1 && brought[0].name == "Night" && brought[0].theme.is_dark());
        assert_eq!(extension.brings, "1 theme");
        assert!(extension.problems.len() == 1 && extension.problems[0].contains("Fog"), "{:?}", extension.problems);
    }

    #[test]
    fn pictures_are_its_own_and_only_a_few() {
        let folder = Folder::new("pictures");
        for name in ["a.png", "b.png", "c.png", "d.png"] {
            folder.write(name, "");
        }
        let with = |pictures: &str| {
            folder.write("extension.toml", &format!("[extension]\nid='x'\nname='X'\nkind='pack'\npictures={pictures}"));
            load(&folder).0
        };
        let names = |x: &Extension| x.pictures.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        let four = with("['a.png', 'b.png', 'c.png', 'd.png']");
        assert_eq!(names(&four), ["a.png", "b.png", "c.png"]);
        assert_eq!(four.problems.len(), 1);
        let strange = with("['b.png', '../a.png', 'gone.png']");
        assert_eq!(names(&strange), ["b.png"]);
        assert_eq!(strange.problems.len(), 2, "{:?}", strange.problems);
    }

    #[test]
    fn the_example_pack_loads() {
        let mut registry = Registry::with_builtins();
        let pack = load_one(Path::new("examples/twilight-pack"), &mut registry);
        assert_eq!((pack.brings.as_str(), pack.problems.len()), ("1 theme, 1 wallpaper, 2 colour pairs", 0));
        assert!(registry.wallpaper("ext.twilight-pack.twilight-lake").is_some());
    }

    #[test]
    fn the_example_integration_loads() {
        let coach = load_one(Path::new("examples/gentle-coach"), &mut Registry::with_builtins());
        assert!(coach.problems.is_empty(), "{:?}", coach.problems);
        assert_eq!(coach.program.unwrap().capabilities, [Capability::Events, Capability::Control]);
    }

    /// every extension in this repository, as the app would read it
    #[test]
    fn everything_that_ships_loads() {
        let mut count = 0;
        for place in ["extensions", "examples"] {
            for folder in std::fs::read_dir(place).unwrap().flatten().map(|e| e.path()).filter(|f| f.join("extension.toml").is_file()) {
                let mut registry = Registry::with_builtins();
                let extension = load_one(&folder, &mut registry);
                // a checkout has no built programs in it, see packaging/build_programs.sh
                let unbuilt = Path::new("programs").join(&extension.id).is_dir() && extension.problems.iter().all(|why| why.ends_with("is missing"));
                assert!(extension.problems.is_empty() || unbuilt, "{}: {:?}", folder.display(), extension.problems);
                assert!(!extension.description.is_empty(), "{} says what it is for", folder.display());
                count += 1;
            }
        }
        assert!(count >= 4);
    }

    #[test]
    fn a_pack_brings_patterns_for_the_studio() {
        use crate::studio::song::{Song, QUARTER};
        let folder = Folder::new("patterns");
        let mut song = Song::new("", 100.0, (4, 2), 1);
        for (at, pitch) in [(0, 38), (0, 65), (QUARTER * 2, 45), (QUARTER * 2, 69)] {
            song.add(at, QUARTER * 2, pitch, 80, crate::midi::Hand::R);
        }
        std::fs::write(folder.0.join("slow.mid"), song.midi()).unwrap();
        folder.write(
            "extension.toml",
            "[extension]\nid='x'\nname='Gospel'\nkind='pack'\n[[patterns]]\nname='Slow'\nfile='slow.mid'\nchord='Dm'\n\
             [[patterns]]\nname='Heard'\ngroup='Other'\nfile='slow.mid'\n[[patterns]]\nname='Odd'\nfile='slow.mid'\nchord='H?'\n",
        );
        let (x, registry) = load(&folder);
        assert_eq!((x.brings.as_str(), x.problems.len()), ("2 playing patterns", 1), "{:?}", x.problems);
        let slow = registry.pattern("ext.x.slow").unwrap();
        assert_eq!((slow.group.as_str(), slow.song.chords.len(), slow.song.notes.len()), ("Gospel", 1, 4));
        assert_eq!(registry.pattern("ext.x.heard").unwrap().group, "Other");
    }

    #[test]
    fn an_integration_can_bring_what_a_pack_does_and_be_set_up() {
        let folder = Folder::new("more");
        folder.write("run.sh", "#!/bin/sh\n");
        let_run(&folder.0.join("run.sh"));
        folder.write("piano.sf2", "sound");
        folder.write("tune.mid", "notes");
        folder.write(
            "extension.toml",
            "[extension]\nid='x'\nname='X'\nkind='integration'\ndescription='Does   it all'\nauthor='Someone'\n\
             [integration]\nengine='process'\nentry='run.sh'\ncapabilities=['panel.show','network']\n\
             [[sounds]]\nname='Upright'\nfile='piano.sf2'\n[[pieces]]\ntitle='Tune'\nfile='tune.mid'\n[[pieces]]\ntitle='Gone'\nfile='gone.mid'\n\
             [[settings]]\nid='goal'\nlabel='Goal'\nkind='slider'\nmin=5\nmax=60\nstep=5\ndefault=20\n[[settings]]\nid='bad'\nlabel='Bad'\nkind='slider'\nmin=5\nmax=1\n",
        );
        let (x, registry) = load(&folder);
        assert_eq!((x.brings.as_str(), x.description.as_str(), x.author.as_str()), ("1 piano sound, 1 piece", "Does it all", "Someone"));
        assert!(x.program.as_ref().is_some_and(|p| p.online && p.capabilities == [Capability::Panel]));
        assert_eq!((registry.sounds.last().unwrap().id.as_str(), registry.pieces.last().unwrap().title.as_str()), ("ext.x.upright", "Tune"));
        assert_eq!(x.problems.len(), 2, "{:?}", x.problems);
        // what was set stays, as long as it fits
        let mut kept = std::collections::BTreeMap::new();
        assert_eq!(x.set_to(&kept)["goal"], 20);
        kept.insert(kept_as("x", "", "goal"), 35.into());
        assert_eq!(x.set_to(&kept)["goal"], 35);
    }

    #[test]
    fn a_change_in_the_folder_is_noticed() {
        let folder = Folder::new("changing");
        folder.write("extension.toml", "[extension]\nid='x'\nname='X'\nkind='pack'");
        let (x, _) = load(&folder);
        let before = x.changed().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        folder.write("__pycache__/x.pyc", "");
        folder.write("art/new.txt", "hello");
        assert!(x.changed().unwrap() > before);
    }

    #[test]
    fn what_is_wrong_with_a_pack_is_said() {
        let folder = Folder::new("wrong");
        folder.write(
            "extension.toml",
            "[extension]\nid='x'\nname='X'\nkind='theme-pack'\n[[wallpapers]]\nname='Gone'\nfile='gone.png'\n[[wallpapers]]\nname='Out'\nfile='../../out.png'\n[[color_pairs]]\nname='Odd'\nleft='red'\nright='#ffffff'",
        );
        let (pack, registry) = load(&folder);
        assert_eq!(pack.problems.len(), 3, "{:?}", pack.problems);
        assert!(pack.problems[1].contains("outside its folder"));
        assert_eq!(registry.wallpapers.len(), Registry::with_builtins().wallpapers.len());
    }

    #[test]
    fn a_program_that_cannot_run_is_not_offered() {
        let folder = Folder::new("program");
        folder.write("extension.toml", "[extension]\nid='x'\nname='X'\nkind='integration'\n[integration]\nengine='process'\nentry='run.sh'\ncapabilities=['player.control','coffee.make','network']");
        folder.write("run.sh", "#!/bin/sh\n");
        let (extension, _) = load(&folder);
        if cfg!(unix) {
            assert!(extension.program.is_none(), "the file isn't executable");
        }
        assert!(extension.problems.iter().any(|p| p.contains("coffee.make")));
        assert!(!extension.problems.iter().any(|p| p.contains("network")));
    }

    #[test]
    fn installing_copies_and_updating_keeps_the_old_one() {
        let (source, home) = (Folder::new("source"), Folder::new("home"));
        source.write("extension.toml", "[extension]\nid='mine'\nname='First'\nkind='theme-pack'");
        source.write("art/note.txt", "one");
        source.write(".git/config", "secret");
        assert_eq!(install_into(&home.0, &source.0).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(home.0.join("mine/art/note.txt")).unwrap(), "one");
        assert!(!home.0.join("mine/.git").exists());

        source.write("art/note.txt", "two");
        install_into(&home.0, &source.0).unwrap();
        assert_eq!(std::fs::read_to_string(home.0.join("mine/art/note.txt")).unwrap(), "two");
        assert_eq!(std::fs::read_to_string(home.0.join(".mine.old/art/note.txt")).unwrap(), "one");
        // adding the installed copy itself changes nothing
        assert!(install_into(&home.0, &home.0.join("mine")).is_ok());
        assert!(home.0.join("mine/extension.toml").exists());
    }

    #[test]
    fn a_utaext_file_is_installed_and_removed() {
        use crate::utaext::tests::zip;
        let (source, home) = (Folder::new("utaext"), Folder::new("utaext-home"));
        let manifest = b"[extension]\nid='one'\nname='One'\nkind='integration'\n[integration]\nengine='process'\nentry='run.sh'";
        // as Windows would pack it, with nobody allowed to run anything
        let file = source.0.join("One.UTAEXT");
        std::fs::write(&file, zip(&[("One/extension.toml", manifest, 0), ("One/run.sh", b"#!/bin/sh\n", 0)])).unwrap();
        assert!(is_extension(&file));
        assert_eq!(install_into(&home.0, &file).unwrap(), "one");
        assert!(!home.0.join(".unpacking").exists());

        let one = load_one(&home.0.join("one"), &mut Registry::with_builtins());
        assert!(one.problems.is_empty() && one.program.is_some(), "{:?}", one.problems);
        assert!(remove_from(&source.0, &one).is_err(), "it isn't in that folder");
        remove_from(&home.0, &one).unwrap();
        assert!(!home.0.join("one").exists());

        std::fs::write(&file, "not a zip file").unwrap();
        assert!(install_into(&home.0, &file).unwrap_err().contains("One.UTAEXT"));
    }

    #[test]
    fn actions_are_read_and_must_fit() {
        let folder = Folder::new("actions");
        folder.write("run.sh", "#!/bin/sh\n");
        let_run(&folder.0.join("run.sh"));
        folder.write(
            "extension.toml",
            "[extension]\nid='x'\nname='X'\nkind='integration'\n[integration]\nengine='process'\nentry='run.sh'\n\
             [[actions]]\nid='a'\nlabel='Do it'\nabout='piece'\ntakes=['pdf','mp3']\n[[actions.choices]]\nid='size'\nlabel='Size'\noptions=['Small','Large']\n\
             [[actions]]\nid='b'\nlabel='Bad'\n[[actions.choices]]\nid='size'\nlabel='Size'\noptions=['Only one']\n\
             [[actions]]\nid='c'\nlabel='Any'\ntakes=['*.*']",
        );
        let (extension, _) = load(&folder);
        assert_eq!(extension.actions.len(), 1);
        assert!(extension.actions[0].is_for_a_piece());
        let takes = |name: &str| extension.actions[0].takes(Path::new(name));
        assert!(takes("/a/Waltz.MP3") && takes("b.pdf") && !takes("mp3") && !takes("c.mp3.zip"));
        assert_eq!(extension.actions[0].choices[0].options, ["Small", "Large"]);
        assert!(extension.problems.iter().any(|p| p.contains("two to twelve")), "{:?}", extension.problems);
    }

    #[test]
    fn an_id_cannot_climb_out() {
        let (source, home) = (Folder::new("climb"), Folder::new("climb-home"));
        source.write("extension.toml", "[extension]\nid='../evil'\nname='E'\nkind='theme-pack'");
        assert!(install_into(&home.0, &source.0).is_err());
    }
}
