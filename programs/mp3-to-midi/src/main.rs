//! Turns a recording of a piano into a piece for Subarashi Player. The model
//! runs on this computer; the recording goes nowhere.
//!
//! The player talks to it in lines of JSON, see examples/README.md. Without
//! the player:
//!
//!   mp3-to-midi recording.mp3 piece.mid folder-of-models [Transkun|ByteDance]

mod bytedance;
mod heard;
mod midi;
mod models;
mod page;
mod sound;
mod transkun;

use models::{Ears, Kind};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// fewer notes than this and it wasn't a piano
const FEWEST: usize = 8;

fn main() {
    be_modest();
    let given: Vec<String> = std::env::args().skip(1).collect();
    if let [recording, piece, models, rest @ ..] = &given[..] {
        let kind = Kind::called(rest.first().map_or("", String::as_str));
        if let Err(why) = by_hand(Path::new(recording), Path::new(piece), Path::new(models), kind) {
            eprintln!("{why}");
            std::process::exit(1);
        }
        return;
    }
    with_the_player();
}

/// let the player, and everything else, go first
fn be_modest() {
    #[cfg(unix)]
    unsafe {
        libc::nice(10);
    }
    #[cfg(windows)]
    {
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn SetPriorityClass(process: isize, class: u32) -> i32;
        }
        const BELOW_NORMAL: u32 = 0x4000;
        unsafe {
            SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL);
        }
    }
}

fn by_hand(recording: &Path, piece: &Path, models: &Path, kind: &Kind) -> Result<(), String> {
    let start = Instant::now();
    kind.fetch(models, &mut |_| true)?;
    let ears = kind.load(models)?;
    let sound = sound::read(recording).map_err(|why| format!("{}: {why}", recording.display()))?;
    let heard = ears.listen(&sound, &mut |_| true)?.unwrap_or_default();
    if heard.notes.len() < FEWEST {
        return Err("no piano was heard in it".into());
    }
    let page = page::work_out(&heard);
    std::fs::write(piece, midi::write(&heard, &page)).map_err(|e| format!("{}: {e}", piece.display()))?;
    println!("{} notes in {:.0} seconds of music, {} beats to a bar, {:.1} s", heard.notes.len(), sound.seconds(), page.bar, start.elapsed().as_secs_f32());
    Ok(())
}

// ---- with the player ----

fn ask(request: Value) {
    let mut out = std::io::stdout().lock();
    // when nobody is there any more, there is nothing left to do
    if writeln!(out, "{request}").and_then(|_| out.flush()).is_err() {
        std::process::exit(0);
    }
}

enum Job {
    Convert {
        recording: PathBuf,
        kind: &'static Kind,
        /// how often Cancel had been pressed when it was asked for
        asked: u32,
    },
    /// throw the models away
    Forget,
}

#[derive(Default)]
struct Shared {
    /// how many recordings wait
    waiting: AtomicUsize,
    /// how often Cancel was pressed; it is about all that were asked for before
    cancelled: AtomicU32,
}

fn with_the_player() {
    let shared = Arc::new(Shared::default());
    let (give, jobs) = channel::<Job>();
    let mut jobs = Some(jobs);
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(event) = serde_json::from_str::<Value>(&line) else { continue };
        let text = |key: &str| event[key].as_str().unwrap_or_default();
        match text("event") {
            "hello" => {
                if let Some(jobs) = jobs.take() {
                    let (data, shared) = (PathBuf::from(text("data")), shared.clone());
                    std::thread::spawn(move || work(&data, &jobs, &shared));
                }
            }
            "action" if text("action") == "forget" => {
                let _ = give.send(Job::Forget);
            }
            "action" => {
                let kind = Kind::called(event["choices"]["model"].as_str().unwrap_or_default());
                for file in event["files"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    shared.waiting.fetch_add(1, Relaxed);
                    let _ = give.send(Job::Convert { recording: file.into(), kind, asked: shared.cancelled.load(Relaxed) });
                }
            }
            "panel" => match text("id") {
                "cancel" => {
                    shared.cancelled.fetch_add(1, Relaxed);
                    ask(json!({ "do": "close_panel" }));
                }
                "close" => ask(json!({ "do": "close_panel" })),
                id => {
                    if let Some(piece) = id.strip_prefix("open:") {
                        ask(json!({ "do": "close_panel" }));
                        ask(json!({ "do": "open", "piece": piece }));
                    }
                }
            },
            "piece_added" => ready(text("piece"), text("id")),
            "shutdown" => break,
            _ => {}
        }
    }
    std::process::exit(0);
}

/// what is going on, on a small card at the side of Home
fn show(blocks: Value) {
    ask(json!({ "do": "show_panel", "place": "side", "title": "MP3 to MIDI", "blocks": blocks }));
}

fn ready(piece: &str, title: &str) {
    ask(json!({ "do": "say", "text": format!("“{title}” is in your library") }));
    show(json!([
        { "type": "text", "text": format!("“{title}” is ready") },
        { "type": "buttons", "buttons": [{ "id": format!("open:{piece}"), "label": "Open", "primary": true }, { "id": "close", "label": "Close" }] },
    ]));
}

fn work(data: &Path, jobs: &Receiver<Job>, shared: &Shared) {
    let models = data.join("models");
    // kept for the next one, in case it wants the same
    let mut ears: Option<(&str, Ears)> = None;
    while let Ok(job) = jobs.recv() {
        let Job::Convert { recording, kind, asked } = job else {
            let gone = std::fs::remove_dir_all(&models).is_ok() || !models.exists();
            ask(json!({ "do": "say", "text": if gone { "The models are gone from this computer" } else { "The models couldn't be removed" } }));
            continue;
        };
        let left = shared.waiting.fetch_sub(1, Relaxed) - 1;
        let stopped = || shared.cancelled.load(Relaxed) != asked;
        let name = recording.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        // one odd file mustn't be the end of all the others
        let all = std::panic::AssertUnwindSafe(|| convert(data, (&recording, &name), kind, left, &mut ears, &stopped));
        match std::panic::catch_unwind(all).unwrap_or_else(|_| Err("Something in it was too much for this".into())) {
            _ if stopped() => {}
            Ok(()) => {}
            Err(why) => {
                eprintln!("{name}: {why}");
                ask(json!({ "do": "say", "text": format!("“{name}”: {why}") }));
                show(json!([
                    { "type": "text", "text": format!("“{name}” couldn't be converted") },
                    { "type": "text", "text": why, "soft": true },
                    { "type": "buttons", "buttons": [{ "id": "close", "label": "Close" }] },
                ]));
            }
        }
        // a few hundred megabytes that nobody may want again today
        if left == 0 {
            ears = None;
        }
    }
}

fn convert(data: &Path, (recording, name): (&Path, &str), kind: &'static Kind, left: usize, ears: &mut Option<(&str, Ears)>, stopped: &dyn Fn() -> bool) -> Result<(), String> {
    // a file that can't be read isn't worth a download
    let sound = sound::read(recording).map_err(|why| capital(&why))?;
    if stopped() {
        return Ok(());
    }
    // the card at the side of Home can't be seen while you play
    ask(json!({ "do": "say", "text": format!("“{name}” is being written down. You can go on playing") }));
    let models = &data.join("models");
    let mut shown: Option<(Instant, u32)> = None;
    let mut progress = |what: &str, done: f32| -> bool {
        if stopped() {
            return false;
        }
        let percent = (done * 100.0) as u32;
        // often enough to move, not so often that the player is kept busy
        if shown.is_none_or(|(at, last)| last != percent && at.elapsed() > Duration::from_millis(200)) {
            shown = Some((Instant::now(), percent));
            let mut blocks = vec![json!({ "type": "text", "text": name }), json!({ "type": "progress", "value": done, "label": format!("{what}, {percent}%") })];
            if left > 0 {
                blocks.push(json!({ "type": "text", "soft": true, "text": format!("{left} more after this") }));
            }
            blocks.push(json!({ "type": "buttons", "buttons": [{ "id": "cancel", "label": "Cancel" }] }));
            show(Value::Array(blocks));
        }
        true
    };
    if !kind.is_here(models) && !kind.fetch(models, &mut |done| progress("Downloading", done))? {
        return Ok(());
    }
    if !progress("Listening", 0.0) {
        return Ok(());
    }
    if ears.as_ref().is_none_or(|(name, _)| *name != kind.name) {
        *ears = None;
        *ears = Some((kind.name, kind.load(models)?));
    }
    let Some((_, ears)) = ears else { return Ok(()) };
    let Some(heard) = ears.listen(&sound, &mut |done| progress("Listening", done))? else { return Ok(()) };
    if heard.notes.len() < FEWEST {
        return Err("No piano was heard in it".into());
    }
    let page = page::work_out(&heard);
    let title = sound.title.clone().unwrap_or_else(|| name.replace('_', " "));
    // the player makes a copy of its own
    let file = data.join("piece.mid");
    std::fs::write(&file, midi::write(&heard, &page)).map_err(|e| format!("There is no place to write it: {e}"))?;
    ask(json!({ "do": "add_piece", "path": file, "title": title, "composer": sound.artist, "id": title }));
    Ok(())
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}
