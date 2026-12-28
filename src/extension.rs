//! Extensions.
//!
//! An extension is a folder holding an `extension.toml` manifest. Two kinds:
//!
//!   * **theme-pack** — data only: wallpapers (image files) and colour pairs.
//!     These fully work today.
//!   * **integration** — code that talks to the player: AI support, a YouTube
//!     uploader, editor integration. The manifest, the event stream they will
//!     subscribe to, and the host capabilities they can request are all defined
//!     now; the execution engines (process, wasm) land next.
//!
//! Extensions live in the user's config directory:
//!   macOS   ~/Library/Application Support/SubarashiPlayer/extensions
//!   Windows %APPDATA%/SubarashiPlayer/extensions
//! A folder `extensions` next to the executable is also scanned, which helps
//! while developing one.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::registry::{hex_color, ColorPair, ColorPairDef, Registry, WallpaperDef, WallpaperSource};

#[derive(Debug, Deserialize)]
pub struct Manifest {
    pub extension: ExtensionInfo,
    #[serde(default)]
    pub wallpapers: Vec<WallpaperEntry>,
    #[serde(default)]
    pub color_pairs: Vec<ColorPairEntry>,
    #[serde(default)]
    pub integration: Option<IntegrationInfo>,
}

#[derive(Debug, Deserialize)]
pub struct ExtensionInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    /// "theme-pack" or "integration"
    pub kind: String,
}

#[derive(Debug, Deserialize)]
pub struct WallpaperEntry {
    pub name: String,
    pub file: String,
}

#[derive(Debug, Deserialize)]
pub struct ColorPairEntry {
    pub name: String,
    pub left: String,
    pub right: String,
}

#[derive(Debug, Deserialize)]
pub struct IntegrationInfo {
    /// "process" or "wasm"
    pub engine: String,
    pub entry: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

pub struct LoadedExtension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub kind: String,
    pub path: PathBuf,
    /// what actually happened when we tried to load it
    pub status: LoadStatus,
}

pub enum LoadStatus {
    /// theme pack loaded; counts of (wallpapers, colour pairs) registered
    ThemePack { wallpapers: usize, color_pairs: usize },
    /// recognised but the execution engines are not built yet
    IntegrationPending,
    Failed(String),
}

impl LoadStatus {
    pub fn describe(&self) -> String {
        match self {
            LoadStatus::ThemePack { wallpapers, color_pairs } => {
                format!("loaded: {wallpapers} wallpapers, {color_pairs} colour pairs")
            }
            LoadStatus::IntegrationPending => "recognised — integration engine coming soon".into(),
            LoadStatus::Failed(e) => format!("failed: {e}"),
        }
    }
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

/// All the places we look for extensions.
pub fn extension_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![config_dir().join("extensions")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("extensions"));
        }
    }
    dirs
}

/// Discover and load every extension into the registry.
pub fn load_extensions(registry: &mut Registry) -> Vec<LoadedExtension> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for dir in extension_dirs() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let manifest_path = path.join("extension.toml");
            if !manifest_path.exists() {
                continue;
            }
            if !seen.insert(path.clone()) {
                continue;
            }
            out.push(load_one(&path, &manifest_path, registry));
        }
    }
    out
}

fn load_one(path: &Path, manifest_path: &Path, registry: &mut Registry) -> LoadedExtension {
    let fallback = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let parsed = std::fs::read_to_string(manifest_path)
        .map_err(|e| e.to_string())
        .and_then(|text| toml::from_str::<Manifest>(&text).map_err(|e| e.to_string()));

    let manifest = match parsed {
        Ok(m) => m,
        Err(e) => {
            return LoadedExtension {
                id: fallback.clone(),
                name: fallback,
                version: String::new(),
                kind: "unknown".into(),
                path: path.to_path_buf(),
                status: LoadStatus::Failed(e),
            };
        }
    };

    let info = &manifest.extension;
    let status = match info.kind.as_str() {
        "theme-pack" => {
            let mut nw = 0;
            let mut nc = 0;
            for w in &manifest.wallpapers {
                let file = path.join(&w.file);
                if file.exists() {
                    let slug = w.name.to_lowercase().replace(' ', "-");
                    registry.add_wallpaper(WallpaperDef {
                        id: format!("ext.{}.{}", info.id, slug),
                        name: w.name.clone(),
                        source: WallpaperSource::ImageFile(file),
                        origin: info.id.clone(),
                    });
                    nw += 1;
                }
            }
            for c in &manifest.color_pairs {
                if let (Some(left), Some(right)) = (hex_color(&c.left), hex_color(&c.right)) {
                    let slug = c.name.to_lowercase().replace(' ', "-");
                    registry.add_color_pair(ColorPairDef {
                        id: format!("ext.{}.{}", info.id, slug),
                        name: c.name.clone(),
                        pair: ColorPair { left, right },
                        origin: info.id.clone(),
                    });
                    nc += 1;
                }
            }
            LoadStatus::ThemePack { wallpapers: nw, color_pairs: nc }
        }
        "integration" => LoadStatus::IntegrationPending,
        other => LoadStatus::Failed(format!("unknown kind {other:?}")),
    };

    LoadedExtension {
        id: info.id.clone(),
        name: info.name.clone(),
        version: info.version.clone(),
        kind: info.kind.clone(),
        path: path.to_path_buf(),
        status,
    }
}
