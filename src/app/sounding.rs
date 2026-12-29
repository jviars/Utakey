//! What the piano sounds like: the sound that comes with the app, one an
//! extension brought, or a SoundFont of your own.

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

use rustysynth::SoundFont;

use super::{file_name, title_from_filename, App};
use crate::extension::config_dir;
use crate::registry::{Registry, SoundDef, SoundSource, OWN_SOUND};

type Read = Result<Arc<SoundFont>, String>;

pub(super) struct Sounds {
    /// the one that comes with the app
    bundled: Arc<SoundFont>,
    /// what everything is played with now, and its id
    pub now: Arc<SoundFont>,
    pub now_id: String,
    /// a big one takes a while to read, so that is done on the side
    coming: Option<(String, Receiver<Read>)>,
}

impl Sounds {
    pub fn new(bundled: Arc<SoundFont>) -> Self {
        Sounds { now: bundled.clone(), bundled, now_id: OWN_SOUND.into(), coming: None }
    }
}

fn yours() -> PathBuf {
    config_dir().join("sounds")
}

fn your_sound(path: PathBuf) -> SoundDef {
    let id = format!("user.{}", path.file_stem().unwrap_or_default().to_string_lossy());
    SoundDef { id, name: title_from_filename(&path), source: SoundSource::File(path), origin: "user".into() }
}

fn is_sound(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("sf2"))
}

/// the SoundFonts you added before
pub(super) fn find_yours(registry: &mut Registry) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(yours()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| is_sound(p)).collect();
    files.sort();
    files.into_iter().for_each(|file| registry.add_sound(your_sound(file)));
}

fn read(path: &Path) -> Read {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    SoundFont::new(&mut BufReader::new(file)).map(Arc::new).map_err(|e| e.to_string())
}

impl App {
    /// a SoundFont of your own was chosen. The app keeps a copy of it
    pub fn add_sound(&mut self, from: &Path) {
        let name = file_name(from);
        if !is_sound(from) {
            return self.say(format!("“{name}” isn't a SoundFont. Those end in .sf2"));
        }
        let to = yours().join(&name);
        let kept = std::fs::create_dir_all(yours()).and_then(|()| if from == to { Ok(0) } else { std::fs::copy(from, &to) });
        if let Err(why) = kept {
            return self.say(format!("“{name}” couldn't be copied: {why}"));
        }
        let sound = your_sound(to);
        self.settings.sound_id = sound.id.clone();
        // the same name may stand for another file now
        self.sounds.now_id.clear();
        self.registry.add_sound(sound);
        self.unsaved = true;
    }

    /// delete the app's copy of a SoundFont of yours
    pub fn remove_sound(&mut self, id: &str) {
        let Some(SoundDef { source: SoundSource::File(path), origin, .. }) = self.registry.sound(id) else { return };
        if origin != "user" || path.parent() != Some(yours().as_path()) {
            return;
        }
        if let Err(why) = std::fs::remove_file(path) {
            return self.say(format!("It couldn't be deleted: {why}"));
        }
        self.registry.sounds.retain(|s| s.id != id);
        if self.settings.sound_id == id {
            self.settings.sound_id = OWN_SOUND.into();
        }
        self.unsaved = true;
    }

    /// is the sound you chose still being read?
    pub fn sound_is_coming(&self) -> bool {
        self.settings.sound_id != self.sounds.now_id
    }

    /// once a frame: play with the sound the settings name
    pub(super) fn follow_sound(&mut self) {
        let wanted = self.settings.sound_id.clone();
        if wanted == self.sounds.now_id {
            self.sounds.coming = None;
            return;
        }
        let read = match &self.sounds.coming {
            Some((id, coming)) if *id == wanted => match coming.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err("it couldn't be read".into()),
                Ok(read) => read,
            },
            _ => match self.registry.sound(&wanted).map(|s| s.source.clone()) {
                Some(SoundSource::File(path)) => {
                    let (done, coming) = channel();
                    std::thread::spawn(move || done.send(read(&path)));
                    self.sounds.coming = Some((wanted, coming));
                    return;
                }
                _ => Ok(self.sounds.bundled.clone()),
            },
        };
        self.sounds.coming = None;
        match read.and_then(|sound| self.audio.set_sound(&sound).map(|()| sound)) {
            Ok(sound) => (self.sounds.now, self.sounds.now_id) = (sound, wanted),
            Err(why) => {
                eprintln!("could not use the sound {wanted}: {why}");
                self.say("That sound can't be played. The app reads plain .sf2 SoundFonts");
                // back to what plays now, which is there for certain
                let now = self.sounds.now_id.clone();
                self.settings.sound_id = if self.registry.sound(&now).is_some() { now } else { OWN_SOUND.into() };
                self.unsaved = true;
            }
        }
    }
}
