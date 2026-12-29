//! Extensions: finding them, installing them, and what their manifests say.
//!
//! An extension is a folder holding an `extension.toml`, usually passed on as
//! one `.spext` file (see `spext.rs`). Two kinds:
//!
//!   * **theme-pack**: only data, wallpapers and colour pairs.
//!   * **integration**: a program of its own that follows the player and can
//!     steer it. It runs only once you have turned it on; `host.rs` runs it.
//!
//! They live in the config directory, and `examples/README.md` says how to
//! write one. A folder `extensions` beside the executable is read as well,
//! which helps while developing.

use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::registry::{hex_color, ColorPair, ColorPairDef, HandColours, Registry, WallpaperDef};
use crate::render::palette::Palette;
use crate::spext::{is_spext, let_run, unpack};

#[derive(Deserialize)]
struct Manifest {
    extension: ExtensionInfo,
    #[serde(default)]
    wallpapers: Vec<WallpaperEntry>,
    #[serde(default)]
    color_pairs: Vec<ColorPairEntry>,
    integration: Option<IntegrationInfo>,
    #[serde(default)]
    actions: Vec<Action>,
}

#[derive(Deserialize)]
struct ExtensionInfo {
    id: String,
    name: String,
    #[serde(default)]
    version: String,
    /// "theme-pack" or "integration"
    kind: String,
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
    /// "piece" if it is something done with a piece
    #[serde(default)]
    pub about: String,
    /// a sentence on the card
    #[serde(default)]
    pub hint: String,
    /// on the button that starts it
    #[serde(default)]
    pub button: String,
    #[serde(default)]
    pub choices: Vec<Choice>,
}

impl Action {
    pub fn is_for_a_piece(&self) -> bool {
        self.about == "piece"
    }
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Choice {
    pub id: String,
    pub label: String,
    /// the first is what it starts out as
    pub options: Vec<String>,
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
}

impl Capability {
    pub const ALL: [Capability; 8] = [
        Capability::Events,
        Capability::Notes,
        Capability::Control,
        Capability::ReadLibrary,
        Capability::ReadScore,
        Capability::AddPieces,
        Capability::Look,
        Capability::Film,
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
        }
    }

    /// what it means for you
    pub fn meaning(self) -> &'static str {
        match self {
            Capability::Events => "Know when music starts, stops and is graded",
            Capability::Notes => "Follow every note as it sounds",
            Capability::Control => "Play, pause, open pieces and set up practice",
            Capability::ReadLibrary => "See your pieces and practice history",
            Capability::ReadScore => "Read the notes of your pieces",
            Capability::AddPieces => "Add pieces to your library",
            Capability::Look => "Change the wallpaper and the rest of the look",
            Capability::Film => "Film your pieces, picture and sound",
        }
    }
}

/// the program behind an integration
#[derive(Clone)]
pub struct Program {
    pub entry: PathBuf,
    pub capabilities: Vec<Capability>,
}

#[derive(Clone)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub folder: PathBuf,
    /// what it brings, in a few words
    pub brings: String,
    pub program: Option<Program>,
    pub actions: Vec<Action>,
    /// whatever in it couldn't be used, and why
    pub problems: Vec<String>,
}

/// The user's config directory for the app, created if missing.
pub fn config_dir() -> PathBuf {
    let base = if cfg!(target_os = "macos") {
        std::env::var("HOME").map(|h| Path::new(&h).join("Library/Application Support")).unwrap_or_else(|_| PathBuf::from("."))
    } else if cfg!(target_os = "windows") {
        std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."))
    } else {
        std::env::var("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|_| {
            std::env::var("HOME").map(|h| Path::new(&h).join(".config")).unwrap_or_else(|_| PathBuf::from("."))
        })
    };
    let dir = base.join("SubarashiPlayer");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// where installed extensions are kept, created if missing
pub fn extensions_dir() -> PathBuf {
    let dir = config_dir().join("extensions");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn places() -> Vec<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("extensions")));
    std::iter::once(extensions_dir()).chain(beside).collect()
}

/// Read every extension there is and register what the theme packs bring.
pub fn load_extensions(registry: &mut Registry) -> Vec<Extension> {
    let mut out: Vec<Extension> = Vec::new();
    for place in places() {
        let mut folders: Vec<PathBuf> = std::fs::read_dir(&place).into_iter().flatten().flatten().map(|e| e.path()).collect();
        folders.sort();
        for folder in folders {
            // a leading dot marks one being installed, or the copy it replaced
            let hidden = folder.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
            if hidden || !folder.join("extension.toml").is_file() {
                continue;
            }
            let mut extension = load_one(&folder, registry);
            if out.iter().any(|other| other.id == extension.id) {
                extension.problems = vec![format!("another extension is already called “{}”", extension.id)];
                extension.program = None;
            }
            out.push(extension);
        }
    }
    out
}

fn read_manifest(folder: &Path) -> Result<Manifest, String> {
    let text = std::fs::read_to_string(folder.join("extension.toml")).map_err(|_| "it has no extension.toml".to_string())?;
    let manifest: Manifest = toml::from_str(&text).map_err(|e| format!("extension.toml can't be read: {}", e.message()))?;
    let id = &manifest.extension.id;
    // these two mark what belongs to the app itself and to you
    let taken = ["builtin", "user"].contains(&id.as_str());
    let fine = !taken && !id.is_empty() && id.len() <= 64 && !id.starts_with('.') && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.".contains(c));
    if !fine {
        return Err("its id must be made of lowercase letters, digits and dashes".into());
    }
    Ok(manifest)
}

/// A file the manifest names. It has to be inside the extension's own folder.
fn own_file(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let inside = Path::new(name).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    let file = folder.join(name);
    if !inside {
        Err(format!("“{name}” is outside its folder"))
    } else if !file.is_file() {
        Err(format!("“{name}” is missing"))
    } else {
        Ok(file)
    }
}

fn load_one(folder: &Path, registry: &mut Registry) -> Extension {
    let mut out = Extension {
        id: folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        name: String::new(),
        version: String::new(),
        folder: folder.to_path_buf(),
        brings: String::new(),
        program: None,
        actions: Vec::new(),
        problems: Vec::new(),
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
    match info.kind.as_str() {
        "theme-pack" => {
            let (mut wallpapers, mut pairs) = (0, 0);
            for w in manifest.wallpapers {
                match read_wallpaper(folder, &out.id, &w) {
                    Ok(def) => {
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
                    _ => out.problems.push(format!("the colours of “{}” must look like #ff9c7d", c.name)),
                }
            }
            let count = |n: usize, what: &str| (n > 0).then(|| format!("{n} {what}{}", if n == 1 { "" } else { "s" }));
            let brings: Vec<String> = [count(wallpapers, "wallpaper"), count(pairs, "colour pair")].into_iter().flatten().collect();
            out.brings = if brings.is_empty() { "Nothing in it yet".into() } else { brings.join(", ") };
        }
        "integration" => match manifest.integration {
            None => out.problems.push("extension.toml has no [integration] part".into()),
            Some(i) if i.engine != "process" => out.problems.push(format!("this version can't run “{}” extensions, only “process” ones", i.engine)),
            Some(i) => {
                match own_file(folder, &i.entry) {
                    Ok(entry) if !can_run(&entry) => out.problems.push(format!("“{}” isn't marked as a program that may run", i.entry)),
                    Ok(entry) => {
                        let capabilities = Capability::ALL.into_iter().filter(|c| i.capabilities.iter().any(|k| k == c.key())).collect();
                        out.program = Some(Program { entry, capabilities });
                    }
                    Err(why) => out.problems.push(why),
                }
                for key in i.capabilities {
                    // using the network needs nothing from the player
                    if key != "network" && !Capability::ALL.iter().any(|c| c.key() == key) {
                        out.problems.push(format!("it asks for “{key}”, which this version doesn't offer"));
                    }
                }
                out.brings = "Runs its own program".into();
                for action in manifest.actions {
                    match wrong_with(&action) {
                        None => out.actions.push(action),
                        Some(why) => out.problems.push(format!("the action “{}” {why}", action.label)),
                    }
                }
            }
        },
        other => out.problems.push(format!("“{other}” isn't a kind of extension this version knows")),
    }
    out
}

/// an action has to fit on its card
fn wrong_with(action: &Action) -> Option<&'static str> {
    let short = |text: &str| (1..=40).contains(&text.chars().count());
    if action.id.is_empty() || !short(&action.label) || action.button.chars().count() > 24 {
        Some("needs an id and a short label")
    } else if action.choices.len() > 6 || action.choices.iter().any(|c| c.id.is_empty() || !short(&c.label)) {
        Some("may have up to six choices, each with an id and a label")
    } else if action.choices.iter().any(|c| !(2..=4).contains(&c.options.len()) || !c.options.iter().all(|o| short(o))) {
        Some("needs two to four options to each choice")
    } else {
        None
    }
}

fn content_id(extension: &str, name: &str) -> String {
    format!("ext.{extension}.{}", name.to_lowercase().replace(' ', "-"))
}

fn read_wallpaper(folder: &Path, extension: &str, w: &WallpaperEntry) -> Result<WallpaperDef, String> {
    let file = own_file(folder, &w.file)?;
    let mut def = WallpaperDef::picture(content_id(extension, &w.name), w.name.clone(), file, extension.to_string());
    let Palette { ground, left, right } = &mut def.palette;
    for (given, color) in [(&w.ink, ground), (&w.left, left), (&w.right, right)] {
        if let Some(given) = given {
            *color = hex_color(given).ok_or_else(|| format!("the colours of “{}” must look like #ff9c7d", w.name))?;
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

/// a `.spext` file, or a folder with a manifest in it
pub fn is_extension(path: &Path) -> bool {
    is_spext(path) || path.join("extension.toml").is_file()
}

/// Copy an extension into the app's own folder. Returns its id. One already
/// installed under that id is set aside, not deleted.
pub fn install(from: &Path) -> Result<String, String> {
    install_into(&extensions_dir(), from)
}

fn install_into(dir: &Path, from: &Path) -> Result<String, String> {
    let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if !is_spext(from) {
        return install_folder(dir, from, &name);
    }
    let open = dir.join(".unpacking");
    let _ = std::fs::remove_dir_all(&open);
    std::fs::create_dir_all(&open).map_err(|e| format!("“{name}” couldn't be opened: {e}"))?;
    let done = unpack(from, &open).map_err(|why| format!("“{name}” can't be added: {why}")).and_then(|folder| {
        // not every zip program notes down which files are programs
        if let Ok(Manifest { integration: Some(i), .. }) = read_manifest(&folder) {
            if let Ok(entry) = own_file(&folder, &i.entry) {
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

/// only what lies in the app's own folder is the app's to delete
pub fn is_ours(extension: &Extension) -> bool {
    extension.folder.parent() == Some(extensions_dir().as_path())
}

fn remove_from(dir: &Path, extension: &Extension) -> Result<(), String> {
    if extension.folder.parent() != Some(dir) {
        return Err(format!("{} isn't in the app's own folder, so it has to be deleted by hand", extension.name));
    }
    std::fs::remove_dir_all(&extension.folder).map_err(|e| format!("{} couldn't be removed: {e}", extension.name))?;
    let folder = extension.folder.file_name().unwrap_or_default().to_string_lossy();
    let _ = std::fs::remove_dir_all(dir.join(format!(".{folder}.old")));
    Ok(())
}

fn install_folder(dir: &Path, from: &Path, name: &str) -> Result<String, String> {
    let id = read_manifest(from).map_err(|why| format!("“{name}” can't be added: {why}"))?.extension.id;
    let home = dir.join(&id);
    if from.canonicalize().ok().is_some_and(|f| home.canonicalize().ok() == Some(f)) {
        return Ok(id);
    }
    let failed = |e: std::io::Error| format!("“{name}” couldn't be copied: {e}");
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
            let dir = std::env::temp_dir().join(format!("subarashi-{name}-{}", std::process::id()));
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

    fn load(folder: &Folder) -> (Extension, Registry) {
        let mut registry = Registry::with_builtins();
        (load_one(&folder.0, &mut registry), registry)
    }

    #[test]
    fn the_example_pack_loads() {
        let mut registry = Registry::with_builtins();
        let pack = load_one(Path::new("examples/twilight-pack"), &mut registry);
        assert_eq!((pack.brings.as_str(), pack.problems.len()), ("1 wallpaper, 2 colour pairs", 0));
        assert!(registry.wallpaper("ext.twilight-pack.twilight-lake").is_some());
    }

    #[test]
    fn the_example_integration_loads() {
        let coach = load_one(Path::new("examples/gentle-coach"), &mut Registry::with_builtins());
        assert!(coach.problems.is_empty(), "{:?}", coach.problems);
        assert_eq!(coach.program.unwrap().capabilities, [Capability::Events, Capability::Control]);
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
    fn a_spext_file_is_installed_and_removed() {
        use crate::spext::tests::zip;
        let (source, home) = (Folder::new("spext"), Folder::new("spext-home"));
        let manifest = b"[extension]\nid='one'\nname='One'\nkind='integration'\n[integration]\nengine='process'\nentry='run.sh'";
        // as Windows would pack it, with nobody allowed to run anything
        let file = source.0.join("One.SPEXT");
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
        assert!(install_into(&home.0, &file).unwrap_err().contains("One.SPEXT"));
    }

    #[test]
    fn actions_are_read_and_must_fit() {
        let folder = Folder::new("actions");
        folder.write("run.sh", "#!/bin/sh\n");
        let_run(&folder.0.join("run.sh"));
        folder.write(
            "extension.toml",
            "[extension]\nid='x'\nname='X'\nkind='integration'\n[integration]\nengine='process'\nentry='run.sh'\n\
             [[actions]]\nid='a'\nlabel='Do it'\nabout='piece'\n[[actions.choices]]\nid='size'\nlabel='Size'\noptions=['Small','Large']\n\
             [[actions]]\nid='b'\nlabel='Bad'\n[[actions.choices]]\nid='size'\nlabel='Size'\noptions=['Only one']",
        );
        let (extension, _) = load(&folder);
        assert_eq!(extension.actions.len(), 1);
        assert!(extension.actions[0].is_for_a_piece());
        assert_eq!(extension.actions[0].choices[0].options, ["Small", "Large"]);
        assert!(extension.problems.iter().any(|p| p.contains("two to four")), "{:?}", extension.problems);
    }

    #[test]
    fn an_id_cannot_climb_out() {
        let (source, home) = (Folder::new("climb"), Folder::new("climb-home"));
        source.write("extension.toml", "[extension]\nid='../evil'\nname='E'\nkind='theme-pack'");
        assert!(install_into(&home.0, &source.0).is_err());
    }
}
