//! What comes in from outside: what a file is to the app, and how many at once,
//! or a folder full of them, get into the library. That is done a few each
//! frame, so that the window goes on answering.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::backup::is_backup;
use super::sounding::is_sound;
use super::{file_name, App};
use crate::extension::is_extension;
use crate::i18n::say;

/// what is read as music without anybody's help
pub const MUSIC: [&str; 6] = ["mid", "midi", "kar", "musicxml", "mxl", "xml"];
/// nobody means to add more than this, or folders deeper than these
const MOST: usize = 5000;
const DEEP: usize = 6;
/// how much of a frame they may take
const A_MOMENT: Duration = Duration::from_millis(9);

#[derive(Default)]
pub(super) struct Incoming {
    files: VecDeque<PathBuf>,
    all: usize,
    failed: usize,
    /// how many pieces there were before
    before: usize,
    /// why another file that came with them was of no use
    refused: Option<String>,
}

/// what is taken for a wallpaper
pub const PICTURES: [&str; 3] = ["png", "jpg", "jpeg"];

/// what the app itself has a use for
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FileKind {
    Music,
    /// a SoundFont
    Sound,
    Extension,
    /// a wallpaper to be
    Picture,
    Backup,
}

/// Something new that is to be shown where it belongs
#[derive(Clone, PartialEq, Debug)]
pub enum Arrived {
    /// the sound that is chosen now
    Sound,
    /// the wallpaper that is chosen now
    Picture,
    /// one by its id, or more than one
    Extension(Option<String>),
}

/// how its name ends, in small letters
fn ending(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn is_music(path: &Path) -> bool {
    MUSIC.contains(&ending(path).as_str())
}

pub fn is_picture(path: &Path) -> bool {
    PICTURES.contains(&ending(path).as_str())
}

/// What a file is, by its name and, where that says little, by what is in it.
/// None is for an extension to know, or nobody.
pub fn kind_of(path: &Path) -> Option<FileKind> {
    if is_extension(path) {
        Some(FileKind::Extension)
    } else if is_sound(path) {
        Some(FileKind::Sound)
    } else if is_picture(path) {
        Some(FileKind::Picture)
    } else if is_backup(path) {
        Some(FileKind::Backup)
    } else {
        is_music(path).then_some(FileKind::Music)
    }
}

/// what to say of a file that nobody has a use for
pub fn of_no_use(path: &Path) -> String {
    let name = file_name(path);
    match ending(path).as_str() {
        "sf3" | "sfz" | "sfark" | "gig" | "dls" => crate::say!("“{name}” can't be read. SoundFonts that end in .sf2 can", name = name),
        "webp" | "gif" | "heic" | "avif" | "bmp" | "tif" | "tiff" => crate::say!("“{name}” can't be read. PNG and JPEG pictures can", name = name),
        _ => crate::say!("The app has no use for “{name}”. It takes music, SoundFonts (.sf2), extensions (.utaext), pictures and its own backups", name = name),
    }
}

/// the music in a folder and in those inside it, by name
pub fn music_in(folder: &Path) -> Vec<PathBuf> {
    fn look(folder: &Path, deep: usize, found: &mut Vec<PathBuf>) {
        let Ok(there) = std::fs::read_dir(folder) else { return };
        for entry in there.flatten() {
            // a link may lead round in a circle, and what is hidden is meant to be
            let Ok(kind) = entry.file_type() else { continue };
            if entry.file_name().to_string_lossy().starts_with('.') || found.len() >= MOST {
                continue;
            }
            let path = entry.path();
            if kind.is_dir() && deep > 0 {
                look(&path, deep - 1, found);
            } else if kind.is_file() && is_music(&path) {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    look(folder, DEEP, &mut found);
    found.sort();
    found
}

/// what came of it, in words
fn summary(added: usize, known: usize, failed: usize) -> String {
    let base = match (added, known) {
        (0, 0) => say("None of those files is music this app can read").into(),
        (0, _) => say("You had all of these already").into(),
        (n, _) => crate::say!("{n} pieces added to your library", n = n),
    };
    if added == 0 && known == 0 {
        return base;
    }
    match failed {
        0 => base,
        1 => crate::say!("{summary}. One file isn't music this app can read", summary = base),
        n => crate::say!("{summary}. {n} files aren't music this app can read", summary = base, n = n),
    }
}

impl App {
    /// add all of these, one after the other
    pub fn bring_in(&mut self, files: Vec<PathBuf>) {
        let before = self.library.pieces.len();
        let incoming = self.incoming.get_or_insert_with(|| Incoming { before, ..Default::default() });
        incoming.all += files.len();
        incoming.files.extend(files);
        let all = incoming.all;
        if all > 60 {
            self.say(crate::say!("Adding {n} files", n = all));
        }
    }

    /// say why a file was of no use, along with what became of the others
    pub fn refuse(&mut self, why: String) {
        match &mut self.incoming {
            Some(incoming) => incoming.refused = Some(why),
            None => self.say(why),
        }
    }

    /// are there files that still have to be looked at?
    pub fn is_adding(&self) -> bool {
        self.incoming.is_some()
    }

    pub(super) fn go_on_adding(&mut self) {
        let began = Instant::now();
        while began.elapsed() < A_MOMENT {
            let Some(incoming) = &mut self.incoming else { return };
            let Some(file) = incoming.files.pop_front() else {
                let Incoming { all, failed, before, .. } = *incoming;
                let refused = incoming.refused.take();
                self.incoming = None;
                self.library.save();
                let added = self.library.pieces.len().saturating_sub(before);
                let summary = summary(added, (all - failed).saturating_sub(added), failed);
                return self.say(match refused {
                    Some(why) => crate::say!("{first}. {second}", first = summary, second = why),
                    None => summary,
                });
            };
            if self.import_music(&file).is_err() {
                if let Some(incoming) = &mut self.incoming {
                    incoming.failed += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_gives_its_music_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("utakey-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Bach/.old")).unwrap();
        for file in ["b.MID", "notes.txt", "Bach/a.kar", "Bach/.old/c.mid", ".hidden.mid"] {
            std::fs::write(dir.join(file), "").unwrap();
        }
        let found: Vec<_> = music_in(&dir).iter().map(|p| p.strip_prefix(&dir).unwrap().to_path_buf()).collect();
        assert_eq!(found, [PathBuf::from("Bach/a.kar"), PathBuf::from("b.MID")]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_is_known_by_how_it_ends() {
        let dir = std::env::temp_dir().join(format!("utakey-kinds-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("mine")).unwrap();
        for file in ["a.UTAEXT", "a.zip", "mine/extension.toml"] {
            std::fs::write(dir.join(file), "").unwrap();
        }
        let kind = |name: &str| kind_of(&dir.join(name));
        assert_eq!([kind("Waltz.MID"), kind("waltz.mxl"), kind("Grand.SF2")], [Some(FileKind::Music), Some(FileKind::Music), Some(FileKind::Sound)]);
        assert_eq!([kind("sea.JPG"), kind("a.UTAEXT"), kind("mine")], [Some(FileKind::Picture), Some(FileKind::Extension), Some(FileKind::Extension)]);
        // a zip file is only a backup if there is one in it
        assert_eq!([kind("a.zip"), kind("talk.mp3"), kind("notes"), kind("sea.webp")], [None; 4]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_is_of_no_use_is_told_what_would_be() {
        assert!(of_no_use(Path::new("/a/Grand.SF3")).ends_with("SoundFonts that end in .sf2 can"));
        assert!(of_no_use(Path::new("sea.webp")).contains("PNG and JPEG"));
        assert!(of_no_use(Path::new("/a/tax.pdf")).starts_with("The app has no use for “tax.pdf”"));
    }

    #[test]
    fn what_came_of_it_is_said_in_a_sentence() {
        assert_eq!(summary(1, 0, 0), "1 piece added to your library");
        assert_eq!(summary(12, 3, 1), "12 pieces added to your library. One file isn't music this app can read");
        assert_eq!(summary(0, 4, 0), "You had all of these already");
        assert_eq!(summary(0, 0, 2), "None of those files is music this app can read");
    }
}
