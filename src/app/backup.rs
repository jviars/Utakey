//! Backing up what is yours in one file, and having it back, here or on
//! another computer. It is an ordinary zip file with the same files in it that
//! the app works with.
//!
//! What can be had again stays out: downloaded pianos and extensions. So does
//! what extensions wrote down, since that may be a password.

use std::path::{Path, PathBuf};

use macroquad::miniquad::date::now;

use super::{fall_back, file_name, patterns, your_picture, App, Screen};
use crate::extension::config_dir;
use crate::i18n::say;
use crate::library::{day_key, Library};
use crate::registry::YOUR_PICTURE;
use crate::settings::Settings;
use crate::studio::Studio;
use crate::utaext;

const LIBRARY: &str = "library.json";
const SETTINGS: &str = "settings.json";
/// all that is backed up, and all that is ever taken out of a backup
const YOURS: [&str; 7] = [LIBRARY, SETTINGS, "picture.jpg", "pieces", "studio", "takes", "patterns"];

/// what is yours in the folder `base`, as one file
fn pack(base: &Path) -> Result<Vec<u8>, String> {
    utaext::pack_some(base, &YOURS)
}

/// Put what is in a backup in the place of what is in `base`. All of it is
/// looked at first, and should it stop halfway everything goes back.
fn unpack(data: &[u8], base: &Path) -> Result<(), String> {
    let failed = |e: std::io::Error| e.to_string();
    let (fresh, aside) = (base.join(".restoring"), base.join(".replaced"));
    for folder in [&fresh, &aside] {
        let _ = std::fs::remove_dir_all(folder);
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let done = utaext::unpack_all(data, &fresh).and_then(|()| is_whole(&fresh)).and_then(|()| {
        let mut moved = Vec::new();
        let swapped = YOURS.iter().try_for_each(|name| {
            let (here, new, old) = (base.join(name), fresh.join(name), aside.join(name));
            if here.exists() {
                std::fs::rename(&here, &old)?;
            }
            moved.push(name);
            if new.exists() { std::fs::rename(&new, &here) } else { Ok(()) }
        });
        swapped.map_err(|e| {
            for name in moved {
                let (here, new, old) = (base.join(name), fresh.join(name), aside.join(name));
                let _ = std::fs::rename(&here, &new);
                let _ = std::fs::rename(&old, &here);
            }
            e.to_string()
        })
    });
    let _ = std::fs::remove_dir_all(&fresh);
    if done.is_ok() {
        let _ = std::fs::remove_dir_all(&aside);
    }
    done
}

/// is what was unpacked here a backup that can be read?
fn is_whole(folder: &Path) -> Result<(), String> {
    let read = |name: &str| std::fs::read_to_string(folder.join(name));
    let library = read(LIBRARY).map_err(|_| say("it isn't a backup of Utakey").to_string())?;
    serde_json::from_str::<Library>(&library).map_err(|_| say("the library in it can't be read").to_string())?;
    if let Ok(settings) = read(SETTINGS) {
        serde_json::from_str::<Settings>(&settings).map_err(|_| say("the settings in it can't be read").to_string())?;
    }
    Ok(())
}

/// Is this zip file one of ours? To be asked of any that is dropped here
pub fn is_backup(file: &Path) -> bool {
    let fits = std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() <= utaext::LARGEST);
    file.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) && fits && std::fs::read(file).is_ok_and(|data| utaext::holds(&data, LIBRARY))
}

impl App {
    /// ask where the backup should go, and make it
    pub fn back_up(&mut self) {
        let name = format!("Utakey {}.zip", day_key(now()));
        let ask = rfd::FileDialog::new().add_filter(say("Backup"), &["zip"]).set_file_name(name);
        if let Some(to) = ask.set_title(say("Where should the backup go?")).save_file() {
            self.or_say(|app| app.back_up_to(&to));
        }
    }

    pub fn back_up_to(&mut self, to: &Path) -> Result<(), String> {
        self.keep_song();
        self.flush();
        let made = pack(&config_dir()).and_then(|data| std::fs::write(to, data).map_err(|e| e.to_string()));
        made.map_err(|why| crate::say!("The backup couldn't be made: {why}", why = why))?;
        self.say(crate::say!("Everything of yours is in “{file}”", file = file_name(to)));
        Ok(())
    }

    /// ask which backup it is; the card that comes next asks whether you mean it
    pub fn choose_backup(&mut self) {
        if let Some(from) = rfd::FileDialog::new().add_filter(say("Backup"), &["zip"]).set_title(say("Which backup?")).pick_file() {
            self.card = Some(crate::cards::Card::Restore(from));
        }
    }

    /// Everything is as it was in a backup. What there is now is backed up
    /// itself first, so that nothing is lost by it.
    pub fn restore(&mut self, from: &Path) -> Result<(), String> {
        let failed = |why: String| crate::say!("“{file}” can't be restored: {why}", file = file_name(from), why = why);
        let size = std::fs::metadata(from).map_err(|e| failed(e.to_string()))?.len();
        if size > utaext::LARGEST {
            return Err(failed(say("it is too large").into()));
        }
        let data = std::fs::read(from).map_err(|e| failed(e.to_string()))?;
        // nothing may be open that would write itself down again afterwards
        if self.screen == Screen::Player {
            self.go_home();
        }
        self.show_pieces();
        self.flush();
        self.keep_backup().map_err(|why| failed(crate::say!("what is here now couldn't be backed up first: {why}", why = why)))?;
        unpack(&data, &config_dir()).map_err(failed)?;
        self.read_again();
        self.say(say("Your backup is restored"));
        Ok(())
    }

    /// a backup nobody asked for, among the app's own files
    fn keep_backup(&self) -> Result<PathBuf, String> {
        let folder = config_dir().join("backups");
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let at = now();
        let file = folder.join(format!("before-restoring-{}-{}.zip", day_key(at), at as u64));
        std::fs::write(&file, pack(&config_dir())?).map_err(|e| e.to_string())?;
        Ok(file)
    }

    /// The files are others than those that were read when the app opened.
    fn read_again(&mut self) {
        // the removed piece and song belonged to what was here before
        (self.removed, self.removed_song) = (None, None);
        let before = std::mem::replace(&mut self.settings, Settings::load());
        // Which programs may run, and what is plugged in, is about this
        // computer. A file never turns a program on.
        let new = &mut self.settings;
        new.extensions_on.clone_from(&before.extensions_on);
        new.agreed.clone_from(&before.agreed);
        new.extension_folders.clone_from(&before.extension_folders);
        new.input_device.clone_from(&before.input_device);
        new.output_device.clone_from(&before.output_device);
        new.window = before.window;

        // The restored language counts at once. Reading extensions again here
        // keeps their problem words in it too, before what is yours below is
        // added back to the registry.
        if self.settings.language != before.language {
            self.language_changed();
        }

        self.registry.patterns.retain(|p| p.origin != "user");
        patterns::yours().into_iter().for_each(|p| self.registry.add_pattern(p));
        self.wallpapers.forget(YOUR_PICTURE);
        self.registry.wallpapers.retain(|w| w.id != YOUR_PICTURE);
        if let Some(picture) = self.settings.picture.clone().filter(|p| p.exists()) {
            self.registry.add_wallpaper(your_picture(picture));
        }
        fall_back(&self.registry, &mut self.settings);

        self.library = Library::load();
        self.studio = Studio::default();
        self.portraits = Default::default();
        let open = self.read_piece(&self.library.current_id).or_else(|_| self.read_piece("bundled.canon"));
        if let Ok((entry, score)) = open {
            self.hold(entry, score);
        }
        self.follow(&before, true);
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("utakey-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pieces")).unwrap();
        dir
    }

    fn library(title: &str) -> String {
        serde_json::to_string(&Library { current_id: title.into(), ..Default::default() }).unwrap()
    }

    #[test]
    fn a_backup_brings_everything_back_and_nothing_else() {
        let (old, new) = (folder("old"), folder("new"));
        std::fs::write(old.join(LIBRARY), library("mine")).unwrap();
        std::fs::write(old.join(SETTINGS), serde_json::to_string(&Settings { volume: 0.25, ..Default::default() }).unwrap()).unwrap();
        std::fs::write(old.join("pieces/a.mid"), "a").unwrap();
        // what stays out of it
        std::fs::create_dir_all(old.join("extension-data/x")).unwrap();
        std::fs::write(old.join("extension-data/x/saved.json"), "a password").unwrap();
        std::fs::create_dir_all(old.join("sounds")).unwrap();
        std::fs::write(old.join("sounds/grand.sf2"), "large").unwrap();

        std::fs::write(new.join(LIBRARY), library("other")).unwrap();
        std::fs::write(new.join("pieces/b.mid"), "b").unwrap();
        std::fs::create_dir_all(new.join("sounds")).unwrap();
        std::fs::write(new.join("sounds/mine.sf2"), "stays").unwrap();

        let data = pack(&old).unwrap();
        assert!(!data.windows(10).any(|w| w == b"a password"));
        unpack(&data, &new).unwrap();
        assert_eq!(std::fs::read_to_string(new.join(LIBRARY)).unwrap(), library("mine"));
        assert!(new.join("pieces/a.mid").is_file() && !new.join("pieces/b.mid").exists());
        assert!(new.join("sounds/mine.sf2").is_file() && !new.join("sounds/grand.sf2").exists() && !new.join("extension-data").exists());
        assert!(!new.join(".restoring").exists() && !new.join(".replaced").exists());
        for dir in [old, new] {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn what_is_no_backup_changes_nothing() {
        let (here, odd) = (folder("here"), folder("odd"));
        std::fs::write(here.join(LIBRARY), library("mine")).unwrap();
        let same = || std::fs::read_to_string(here.join(LIBRARY)).unwrap() == library("mine");
        assert!(unpack(b"not a zip file", &here).is_err() && same());
        // an ordinary zip file, and one whose library is damaged
        std::fs::write(odd.join("pieces/a.mid"), "a").unwrap();
        assert!(unpack(&pack(&odd).unwrap(), &here).unwrap_err().contains("isn't a backup") && same());
        std::fs::write(odd.join(LIBRARY), "{\"pieces\": 3").unwrap();
        assert!(unpack(&pack(&odd).unwrap(), &here).unwrap_err().contains("can't be read") && same());
        std::fs::write(odd.join(LIBRARY), library("odd")).unwrap();
        std::fs::write(odd.join(SETTINGS), "{\"volume\": \"loud\"}").unwrap();
        assert!(unpack(&pack(&odd).unwrap(), &here).unwrap_err().contains("settings") && same());
        for dir in [here, odd] {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
