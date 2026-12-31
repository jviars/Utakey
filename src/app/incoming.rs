//! Many files at once, or a folder full of them. They come into the library a
//! few each frame, so that the window goes on answering.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::App;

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
}

pub fn is_music(path: &Path) -> bool {
    path.extension().is_some_and(|e| MUSIC.iter().any(|m| e.eq_ignore_ascii_case(m)))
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
    let pieces = |n: usize| if n == 1 { "1 piece".to_string() } else { format!("{n} pieces") };
    let lost = match failed {
        0 => String::new(),
        1 => ". One file isn't music this app can read".into(),
        n => format!(". {n} files aren't music this app can read"),
    };
    match (added, known) {
        (0, 0) => "None of those files is music this app can read".into(),
        (0, _) => format!("You had all of these already{lost}"),
        (n, _) => format!("{} added to your library{lost}", pieces(n)),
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
            self.say(format!("Adding {all} files"));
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
                self.incoming = None;
                self.library.save();
                let added = self.library.pieces.len().saturating_sub(before);
                return self.say(summary(added, (all - failed).saturating_sub(added), failed));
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
    fn what_came_of_it_is_said_in_a_sentence() {
        assert_eq!(summary(1, 0, 0), "1 piece added to your library");
        assert_eq!(summary(12, 3, 1), "12 pieces added to your library. One file isn't music this app can read");
        assert_eq!(summary(0, 4, 0), "You had all of these already");
        assert_eq!(summary(0, 0, 2), "None of those files is music this app can read");
    }
}
