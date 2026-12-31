//! The two models: what they are, and fetching one the first time it is
//! wanted. They stay where the people who prepared them put them, always at
//! the same version, and each file is checked before it is used.
//!
//! The computer's own `curl` does the fetching, and only ever writes into a
//! pipe, so it stops by itself when this program is gone.

use crate::bytedance::{self, ByteDance};
use crate::heard::{Heard, Tell};
use crate::sound::Sound;
use crate::transkun::{self, Transkun};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct Kind {
    /// as in extension.toml
    pub name: &'static str,
    from: &'static str,
    /// name, size and SHA-256
    files: &'static [(&'static str, u64, &'static str)],
}

pub const KINDS: [Kind; 2] = [
    Kind {
        name: "Transkun",
        from: "https://huggingface.co/ossia-music/transkun-onnx/resolve/adc369fe4e717eccd03c6ccae3d1a178c1a75bc3",
        files: &[
            (transkun::FILES[0], 52_751_470, "0432dad85ef3fb043f01fbdafd270c0185df20bb0c5c68b5a750cabc76f5cd7d"),
            (transkun::FILES[1], 3_439_338, "4b661adf86a0cc6c8016f14c6f3db6700aac039e7d19dce0a1370803d03aa3e1"),
            (transkun::FILES[2], 1_876_884, "449f2a5269cde41f6705cfde7157240ce7c8930f20b50909d57e633395bbf0f4"),
            (transkun::FILES[3], 98_304, "b059ebf1e5550a8186b120ddf3f068dd9075e72338051bcd0349c1f436ddb14f"),
            (transkun::FILES[4], 360, "cd2920adac71c7495a8fbf9586d04c2737a9440d280fdc4a619f636837b98fee"),
        ],
    },
    Kind {
        name: "ByteDance",
        from: "https://huggingface.co/ossia-music/piano-transcription-onnx/resolve/909c172ce0fc045c2953644aa7b9c85a7d428447",
        files: &[(bytedance::FILES[0], 154_214_202, "0e451a3dc04c4eba1b7ba980264ccaeafe45b115252d3d5892bbc5764c45356e")],
    },
];

pub enum Ears {
    Transkun(Box<Transkun>),
    ByteDance(Box<ByteDance>),
}

impl Ears {
    pub fn listen(&self, sound: &Sound, tell: Tell) -> Result<Option<Heard>, String> {
        match self {
            Ears::Transkun(model) => model.listen(sound, tell),
            Ears::ByteDance(model) => model.listen(sound, tell),
        }
    }
}

impl Kind {
    pub fn called(name: &str) -> &'static Kind {
        KINDS.iter().find(|k| k.name.eq_ignore_ascii_case(name)).unwrap_or(&KINDS[0])
    }

    fn folder(&self, models: &Path) -> PathBuf {
        models.join(self.name.to_lowercase())
    }

    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|f| f.1).sum()
    }

    /// is all of it here? Each file only gets its name once it was checked
    pub fn is_here(&self, models: &Path) -> bool {
        self.files.iter().all(|(name, size, _)| self.folder(models).join(name).metadata().is_ok_and(|m| m.len() == *size))
    }

    pub fn load(&self, models: &Path) -> Result<Ears, String> {
        let folder = self.folder(models);
        if self.name == KINDS[0].name { Transkun::load(&folder).map(|m| Ears::Transkun(Box::new(m))) } else { ByteDance::load(&folder).map(|m| Ears::ByteDance(Box::new(m))) }
    }

    /// fetch what isn't here yet; false if it was told to stop
    pub fn fetch(&self, models: &Path, tell: Tell) -> Result<bool, String> {
        let folder = self.folder(models);
        std::fs::create_dir_all(&folder).map_err(|e| format!("There is no place for the model: {e}"))?;
        let mut before = 0;
        for (name, size, sum) in self.files {
            let whole = folder.join(name);
            if !whole.metadata().is_ok_and(|m| m.len() == *size) {
                let part = folder.join(format!("{name}.part"));
                let mut told = |got: u64| tell((before + got) as f32 / self.bytes() as f32);
                let got = bring(&format!("{}/{name}", self.from), &part, *size, sum, &mut told);
                if !matches!(got, Ok(true)) {
                    let _ = std::fs::remove_file(&part);
                    return got;
                }
                std::fs::rename(&part, &whole).map_err(|e| format!("The model couldn't be kept: {e}"))?;
            }
            before += size;
        }
        Ok(true)
    }
}

fn bring(url: &str, to: &Path, size: u64, sum: &str, tell: &mut dyn FnMut(u64) -> bool) -> Result<bool, String> {
    let mut curl = Command::new("curl");
    curl.args(["--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "20", "--speed-time", "30", "--speed-limit", "1000", "--retry", "2", url]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        curl.creation_flags(NO_WINDOW);
    }
    let mut curl = curl.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|_| "The model can't be downloaded without curl, which isn't on this computer")?;
    let full = |e: std::io::Error| format!("The model couldn't be kept: {e}");
    let mut from = curl.stdout.take().expect("it was asked for");
    let mut fetch = || -> Result<Option<(u64, String)>, String> {
        let mut file = File::create(to).map_err(full)?;
        let (mut hash, mut got, mut some) = (Sha256::new(), 0u64, vec![0u8; 1 << 16]);
        loop {
            let n = from.read(&mut some).map_err(|e| format!("The download stopped: {e}"))?;
            if n == 0 {
                break;
            }
            got += n as u64;
            // more than there should be is something else
            if got > size {
                break;
            }
            hash.update(&some[..n]);
            file.write_all(&some[..n]).map_err(full)?;
            if !tell(got) {
                return Ok(None);
            }
        }
        file.sync_all().map_err(full)?;
        Ok(Some((got, hash.finalize().iter().map(|b| format!("{b:02x}")).collect())))
    };
    let fetched = fetch();
    let stopped = !matches!(fetched, Ok(Some((got, _))) if got <= size);
    if stopped {
        let _ = curl.kill();
    }
    let end = curl.wait_with_output().map_err(|e| format!("The download stopped: {e}"))?;
    match fetched? {
        None => Ok(false),
        Some(_) if !end.status.success() && !stopped => {
            eprintln!("{}", String::from_utf8_lossy(&end.stderr).trim());
            Err("The model couldn't be downloaded. Is this computer online?".into())
        }
        Some((_, got)) if got == sum => Ok(true),
        Some(_) => Err("What was downloaded isn't the model it should be, so it was thrown away".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_one_is_what_an_unknown_name_gets() {
        assert_eq!(Kind::called("bytedance").name, "ByteDance");
        assert_eq!(Kind::called("").name, "Transkun");
        assert_eq!(KINDS.map(|k| k.bytes() / 1_000_000), [58, 154]);
    }

    #[test]
    fn half_a_model_is_none() {
        let folder = std::env::temp_dir().join(format!("mp3-to-midi-{}", std::process::id()));
        let there = folder.join("bytedance");
        std::fs::create_dir_all(&there).unwrap();
        std::fs::write(there.join(bytedance::FILES[0]), b"half").unwrap();
        assert!(!KINDS[1].is_here(&folder) && !KINDS[0].is_here(&folder));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
