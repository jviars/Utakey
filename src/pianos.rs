//! Pianos to download: free recordings of real instruments, too large to come
//! with the app. They stay where the people who made them put them, and are
//! fetched only when you ask.
//!
//! The computer's own `curl` and `tar` do the work, and both only ever write
//! into a pipe. So nothing in a file from elsewhere can choose where it lands,
//! and both stop by themselves when the app is gone.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use crate::i18n::say;

pub struct Piano {
    /// what it is called here, and the name of its file
    pub name: &'static str,
    /// the instrument that was recorded
    pub about: &'static str,
    pub by: &'static str,
    pub licence: &'static str,
    /// its own page
    pub page: &'static str,
    url: &'static str,
    /// how large the download is
    pub bytes: u64,
}

pub const PIANOS: [Piano; 4] = [
    Piano {
        name: "Salamander Grand",
        about: "Yamaha C5 grand",
        by: "Alexander Holm",
        licence: "CC BY 3.0",
        page: "https://freepats.zenvoid.org/Piano/acoustic-grand-piano.html",
        url: "https://freepats.zenvoid.org/Piano/SalamanderGrandPiano/SalamanderGrandPiano-SF2-V3+20200602.tar.xz",
        bytes: 310_397_984,
    },
    Piano {
        name: "Disklavier Grand",
        about: "Yamaha Disklavier Pro",
        by: "Zenph Studios and FreePats",
        licence: "CC BY 3.0",
        page: "https://freepats.zenvoid.org/Piano/acoustic-grand-piano.html",
        url: "https://freepats.zenvoid.org/Piano/YDP-GrandPiano/YDP-GrandPiano-SF2-20160804.tar.bz2",
        bytes: 36_737_684,
    },
    Piano {
        name: "Old Player Piano",
        about: "Francis Bacon player piano",
        by: "Piotr Barcz",
        licence: "CC0",
        page: "https://freepats.zenvoid.org/Piano/honky-tonk-piano.html",
        url: "https://github.com/freepats/old-piano-FB/releases/download/2020-04-01/PianoFB-SF2-20200401.7z",
        bytes: 55_558_153,
    },
    Piano {
        name: "Electric Piano",
        about: "Made by a synthesizer",
        by: "FreePats",
        licence: "CC0",
        page: "https://freepats.zenvoid.org/ElectricPiano/synthesized-piano.html",
        url: "https://github.com/freepats/fm-piano1/releases/download/2019-09-16/FM-Piano1-SF2-20190916.7z",
        bytes: 13_727_542,
    },
];

/// nothing that unpacks to more than this is kept
const LARGEST: u64 = 3 << 30;

impl Piano {
    /// what it is called where you choose it; its file and API name stays English
    pub fn display_name(&self) -> &'static str {
        match self.name {
            "Salamander Grand" => say("Salamander Grand"),
            "Disklavier Grand" => say("Disklavier Grand"),
            "Old Player Piano" => say("Old Player Piano"),
            "Electric Piano" => say("Electric Piano"),
            other => other,
        }
    }

    /// the instrument that was recorded, in the interface's language
    pub fn display_about(&self) -> &'static str {
        match self.about {
            "Yamaha C5 grand" => say("Yamaha C5 grand"),
            "Yamaha Disklavier Pro" => say("Yamaha Disklavier Pro"),
            "Francis Bacon player piano" => say("Francis Bacon player piano"),
            "Made by a synthesizer" => say("Made by a synthesizer"),
            other => other,
        }
    }

    pub fn called(name: &str) -> Option<&'static Piano> {
        PIANOS.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// the instrument, and who to thank for it
    pub fn credit(&self) -> String {
        crate::say!("{about}. {by}. {licence}", about = self.display_about(), by = self.by, licence = self.licence)
    }

    pub fn megabytes(&self) -> String {
        crate::say!("{size} MB", size = crate::i18n::fixed(self.bytes as f64 / 1e6, 0))
    }

    /// where to fetch it from, and how large that is; elsewhere for a test
    fn source(&self) -> (String, u64) {
        let file = self.url.rsplit('/').next().unwrap_or_default();
        crate::harness::pianos_from().map_or((self.url.into(), self.bytes), |(host, bytes)| (format!("{host}/{file}"), bytes))
    }
}

/// what the thread that fetches and the rest of the app both know
#[derive(Default)]
struct Shared {
    got: AtomicU64,
    unpacking: AtomicBool,
    stopped: AtomicBool,
    /// the program that is at work
    working: Mutex<Option<Child>>,
}

pub struct Download {
    pub piano: &'static Piano,
    whole: u64,
    shared: Arc<Shared>,
    done: Receiver<Result<PathBuf, String>>,
}

impl Download {
    /// fetch it and put it in `folder`, on the side
    pub fn start(piano: &'static Piano, folder: PathBuf) -> Self {
        let (url, whole) = piano.source();
        let shared = Arc::new(Shared::default());
        let (tell, done) = channel();
        let there = shared.clone();
        std::thread::spawn(move || tell.send(bring(&url, whole, &folder, piano.name, &there)));
        Download { piano, whole, shared, done }
    }

    /// 0..1, and `None` once all of it is here and being unpacked
    pub fn progress(&self) -> Option<f32> {
        let got = self.shared.got.load(Relaxed) as f64 / self.whole.max(1) as f64;
        (!self.shared.unpacking.load(Relaxed)).then_some(got.min(1.0) as f32)
    }

    /// the file, or why there is none, once that is settled
    pub fn finished(&self) -> Option<Result<PathBuf, String>> {
        match self.done.try_recv() {
            Ok(end) => Some(end),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(say("it stopped halfway").into())),
        }
    }
}

impl Drop for Download {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Relaxed);
        if let Some(child) = self.shared.working.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = child.kill();
        }
    }
}

fn bring(url: &str, whole: u64, folder: &Path, name: &str, shared: &Shared) -> Result<PathBuf, String> {
    // on the way they have names the app takes for nothing
    let (packed, plain) = (folder.join(format!("{name}.download")), folder.join(format!("{name}.unpacking")));
    let brought = std::fs::create_dir_all(folder)
        .map_err(|e| e.to_string())
        .and_then(|()| fetch(url, whole, &packed, shared))
        .and_then(|()| {
            shared.unpacking.store(true, Relaxed);
            unpack(&packed, &plain, LARGEST, shared)
        })
        .and_then(|()| {
            let to = folder.join(format!("{name}.sf2"));
            std::fs::rename(&plain, &to).map(|()| to).map_err(|e| e.to_string())
        });
    let _ = std::fs::remove_file(&packed);
    let _ = std::fs::remove_file(&plain);
    brought
}

/// what is left of downloads that were cut short
pub fn sweep(folder: &Path) {
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()) {
        let half = file.extension().is_some_and(|e| e == "download" || e == "unpacking");
        if half && file.file_stem().and_then(|s| s.to_str()).is_some_and(|s| Piano::called(s).is_some()) {
            let _ = std::fs::remove_file(file);
        }
    }
}

fn fetch(url: &str, whole: u64, to: &Path, shared: &Shared) -> Result<(), String> {
    let host = url.split('/').nth(2).unwrap_or_default();
    // whatever it is sent on to must be as safe as where it began
    let only = if url.starts_with("http://127.0.0.1:") { "=http" } else { "=https" };
    let mut curl = Command::new(program("curl"));
    // -q: no settings of the person's own
    curl.args(["-q", "--fail", "--silent", "--location", "--max-redirs", "5", "--proto", only, "--proto-redir", only]);
    curl.args(["--connect-timeout", "20", "--speed-limit", "500", "--speed-time", "45", "--"]).arg(url);
    let end = pour(curl, to, whole, shared, Some(&shared.got))?;
    match end.code {
        _ if end.written == whole && !end.more => Ok(()),
        // when there is more than there should be, curl is stopped, and what it
        // says then means nothing
        code if end.more || code == Some(0) => Err(crate::say!("{host} has a different file there now", host = host)),
        Some(22) => Err(crate::say!("{host} doesn't have it any more", host = host)),
        Some(5..=7) => Err(crate::say!("{host} can't be reached. Is this computer online?", host = host)),
        _ => Err(say("the connection broke off").into()),
    }
}

/// take the one SoundFont out of an archive
fn unpack(from: &Path, to: &Path, largest: u64, shared: &Shared) -> Result<(), String> {
    let mut tar = Command::new(program("tar"));
    if cfg!(target_os = "linux") && !Path::new("/usr/bin/bsdtar").exists() {
        tar.arg("--wildcards");
    }
    // -O: into the pipe, whatever the file would like to be called
    tar.arg("-xOf").arg(from).arg("*.sf2");
    let end = pour(tar, to, largest, shared, None)?;
    if end.more {
        return Err(say("there is too much in it").into());
    }
    let mut head = [0; 12];
    let read = File::open(to).and_then(|mut file| file.read_exact(&mut head));
    if end.code != Some(0) || read.is_err() || &head[..4] != b"RIFF" || &head[8..] != b"sfbk" {
        return Err(say("there is no SoundFont in it that can be unpacked here").into());
    }
    Ok(())
}

/// the computer's own, never one that only happens to be found first
fn program(name: &str) -> PathBuf {
    if cfg!(target_os = "windows") {
        let windows = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        return Path::new(&windows).join("System32").join(format!("{name}.exe"));
    }
    let better = Path::new("/usr/bin/bsdtar");
    if name == "tar" && better.exists() { better.into() } else { Path::new("/usr/bin").join(name) }
}

struct Poured {
    written: u64,
    /// there was more than there may be
    more: bool,
    code: Option<i32>,
}

/// write what a program says into a file, at most `most` bytes of it
fn pour(mut command: Command, to: &Path, most: u64, shared: &Shared, count: Option<&AtomicU64>) -> Result<Poured, String> {
    #[cfg(target_os = "windows")]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let mut out = File::create(to).map_err(|e| crate::say!("it can't be written: {error}", error = e))?;
    let started = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let child = started.map_err(|_| crate::say!("this computer has no {program}", program = Path::new(command.get_program()).display()))?;
    let mut from = {
        let mut working = shared.working.lock().unwrap_or_else(|e| e.into_inner());
        let child = working.insert(child);
        // it may have been stopped before there was anything to stop
        if shared.stopped.load(Relaxed) {
            let _ = child.kill();
        }
        child.stdout.take().ok_or(say("it can't be read"))?
    };
    let (mut written, mut more, mut failed) = (0, false, None);
    let mut buffer = vec![0; 1 << 16];
    while let Ok(n @ 1..) = from.read(&mut buffer) {
        let fits = n.min((most - written) as usize);
        if let Err(why) = out.write_all(&buffer[..fits]) {
            failed = Some(crate::say!("it can't be written: {error}", error = why));
            break;
        }
        written += fits as u64;
        if let Some(count) = count {
            count.store(written, Relaxed);
        }
        if fits < n {
            more = true;
            break;
        }
    }
    drop(from);
    let child = shared.working.lock().unwrap_or_else(|e| e.into_inner()).take();
    let code = child.and_then(|mut child| {
        if more || failed.is_some() {
            let _ = child.kill();
        }
        child.wait().ok()?.code()
    });
    if shared.stopped.load(Relaxed) {
        return Err(say("it was stopped").into());
    }
    failed.map_or(Ok(Poured { written, more, code }), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("utakey-pianos-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// a server on this computer that says one thing to whoever asks first
    fn serve(status: &'static str, body: Vec<u8>, claims: usize) -> String {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = format!("http://{}", door.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut line, _) = door.accept().unwrap();
            let _ = line.read(&mut [0; 4096]);
            let _ = write!(line, "HTTP/1.1 {status}\r\nContent-Length: {claims}\r\nConnection: close\r\n\r\n");
            let _ = line.write_all(&body);
        });
        host
    }

    #[test]
    fn what_is_offered_is_safe_to_fetch() {
        for piano in &PIANOS {
            assert!(piano.url.starts_with("https://freepats.zenvoid.org/") || piano.url.starts_with("https://github.com/freepats/"), "{}", piano.name);
            assert!(piano.page.starts_with("https://freepats.zenvoid.org/"), "{}", piano.name);
            assert!(piano.bytes > 1 << 20 && !piano.by.is_empty() && !piano.licence.is_empty());
            // its name is also that of its file
            assert!(piano.name.chars().all(|c| c.is_ascii_alphanumeric() || c == ' '), "{}", piano.name);
        }
    }

    #[test]
    fn a_download_is_whole_or_it_is_nothing() {
        let there = folder("fetch");
        let file = there.join("a");
        let body = vec![7; 300_000];
        let shared = Shared::default();
        assert_eq!(fetch(&serve("200 OK", body.clone(), body.len()), 300_000, &file, &shared), Ok(()));
        assert_eq!((std::fs::read(&file).unwrap() == body, shared.got.load(Relaxed)), (true, 300_000));
        let bad = |status, body: Vec<u8>, claims, whole| fetch(&serve(status, body, claims), whole, &file, &Shared::default()).unwrap_err();
        assert!(bad("404 Not Found", vec![], 0, 10).contains("doesn't have it"));
        assert!(bad("200 OK", vec![1; 20], 20, 10).contains("different file"));
        assert!(bad("200 OK", vec![1; 5], 5, 10).contains("different file"));
        assert!(bad("200 OK", vec![1; 5], 10, 10).contains("broke off"));
        // nobody there, and nobody it may be sent on to
        assert!(fetch("http://127.0.0.1:9/", 10, &file, &Shared::default()).unwrap_err().contains("can't be reached"));
        assert!(fetch("file:///etc/hosts", 10, &file, &Shared::default()).is_err());
        let _ = std::fs::remove_dir_all(there);
    }

    #[test]
    fn only_the_soundfont_comes_out_and_only_where_it_should() {
        let there = folder("unpack");
        let inside = there.join("in");
        std::fs::create_dir_all(&inside).unwrap();
        let font = [b"RIFF\x04\0\0\0sfbk".as_slice(), &[5; 5000]].concat();
        std::fs::write(inside.join("Piano.sf2"), &font).unwrap();
        std::fs::write(inside.join("readme.txt"), "hello").unwrap();
        let (packed, plain) = (there.join("a.tar"), there.join("out"));
        let pack = |what: &str| assert!(Command::new("/usr/bin/tar").current_dir(&there).args(["-cf", "a.tar", what]).status().unwrap().success());
        if cfg!(target_os = "windows") {
            return;
        }
        pack("in");
        assert_eq!(unpack(&packed, &plain, 1 << 20, &Shared::default()), Ok(()));
        assert!(std::fs::read(&plain).unwrap() == font);
        assert!(unpack(&packed, &plain, 1000, &Shared::default()).unwrap_err().contains("too much"));
        pack("in/readme.txt");
        assert!(unpack(&packed, &plain, 1 << 20, &Shared::default()).is_err());
        std::fs::write(&packed, "this is no archive").unwrap();
        assert!(unpack(&packed, &plain, 1 << 20, &Shared::default()).is_err());
        let stopped = Shared { stopped: true.into(), ..Shared::default() };
        assert_eq!(unpack(&packed, &plain, 1 << 20, &stopped), Err("it was stopped".into()));
        let _ = std::fs::remove_dir_all(there);
    }
}
