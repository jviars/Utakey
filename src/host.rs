//! Runs integrations: programs of their own that the player talks to over
//! their standard input and output, one JSON object to a line.
//!
//! The player writes events, `{"event":"play","at":12.5}`. The program writes
//! requests, `{"do":"seek","to":30}`. Neither side ever waits for the other:
//! a program that stops listening misses events, and the music plays on.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, sync_channel, Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::events::{AppEvent, EventBus};
use crate::extension::{Capability, Extension};

/// changes when a program written for it would stop working
const PROTOCOL: u32 = 1;
/// events a program may fall behind by before it starts to miss some
const BACKLOG: usize = 2048;
/// longer than any request there is
const LONGEST_LINE: u64 = 64 * 1024;
/// requests taken from one program in one frame
const PER_FRAME: usize = 64;

#[derive(Deserialize, Debug, PartialEq)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Request {
    Play,
    Pause,
    Seek { to: f32 },
    /// open a piece from the library by its id, playing unless told not to
    Open {
        piece: String,
        #[serde(default)]
        paused: bool,
    },
    SetSpeed { percent: f32 },
    SetLoop { from: f32, to: f32 },
    ClearLoop,
    /// add a midi file to the library
    AddPiece {
        path: std::path::PathBuf,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        composer: Option<String>,
    },
    /// how the piece is practised; `app.rs` knows which words it takes
    SetPractice(Map<String, Value>),
    /// how the player looks, likewise
    SetLook(Map<String, Value>),
    /// film a piece for a program listening on `port` of this computer; see
    /// `film.rs` for what is sent there
    Film(FilmRequest),
    /// show a short message
    Say { text: String },
    /// ask for "state", "library", "score" or "look"; the answer comes as an
    /// event. The score may be of another piece than the open one
    Get {
        what: Topic,
        #[serde(default)]
        piece: Option<String>,
    },
}

#[derive(Deserialize, Debug, PartialEq)]
pub struct FilmRequest {
    pub port: u16,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// the open one, if none is named
    #[serde(default)]
    pub piece: Option<String>,
    #[serde(default)]
    pub title: bool,
    /// as in the player, if it isn't said
    #[serde(default)]
    pub sheet_music: Option<bool>,
    /// a passage, in seconds
    #[serde(default)]
    pub from: Option<f32>,
    #[serde(default)]
    pub to: Option<f32>,
}

/// something a program wants. If it numbered its request, it gets an answer
/// with that number on it
#[derive(Debug, PartialEq)]
pub struct Ask {
    /// the extension's id
    pub by: String,
    pub id: Option<Value>,
    pub what: Request,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    State,
    Library,
    Score,
    Look,
}

impl Request {
    /// what the program must have asked for in its manifest
    fn needs(&self) -> Option<Capability> {
        match self {
            Request::Play | Request::Pause | Request::Seek { .. } | Request::Open { .. } | Request::SetSpeed { .. } | Request::SetLoop { .. } | Request::ClearLoop | Request::SetPractice(_) => {
                Some(Capability::Control)
            }
            Request::SetLook(_) | Request::Get { what: Topic::Look, .. } => Some(Capability::Look),
            Request::Film(_) => Some(Capability::Film),
            Request::AddPiece { .. } => Some(Capability::AddPieces),
            Request::Say { .. } => None,
            Request::Get { what: Topic::State, .. } => Some(Capability::Events),
            Request::Get { what: Topic::Library, .. } => Some(Capability::ReadLibrary),
            Request::Get { what: Topic::Score, .. } => Some(Capability::ReadScore),
        }
    }
}

/// the way in to one running program
#[derive(Clone)]
struct Line {
    id: String,
    capabilities: Vec<Capability>,
    out: SyncSender<String>,
}

struct Running {
    line: Line,
    name: String,
    child: Child,
    heard: Receiver<String>,
    /// the last thing it complained about
    last_words: Arc<Mutex<String>>,
}

#[derive(Default)]
pub struct Host {
    running: Vec<Running>,
    /// shared with the event bus, which writes to everyone who listens
    lines: Arc<Mutex<Vec<Line>>>,
}

impl Host {
    pub fn new(bus: &EventBus) -> Self {
        let host = Host::default();
        let lines = host.lines.clone();
        bus.subscribe(Arc::new(move |event| {
            let wanted = if matches!(event, AppEvent::NoteOn { .. }) { Capability::Notes } else { Capability::Events };
            let Ok(lines) = lines.lock() else { return };
            let mut listeners = lines.iter().filter(|l| l.capabilities.contains(&wanted)).peekable();
            if listeners.peek().is_none() {
                return;
            }
            let Ok(text) = serde_json::to_string(event) else { return };
            for line in listeners {
                let _ = line.out.try_send(text.clone());
            }
        }));
        host
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.running.iter().any(|r| r.line.id == id)
    }

    /// is anyone following note by note?
    pub fn follows_notes(&self) -> bool {
        self.running.iter().any(|r| r.line.capabilities.contains(&Capability::Notes))
    }

    pub fn start(&mut self, extension: &Extension) -> Result<(), String> {
        let Some(program) = &extension.program else { return Err("has nothing to run".into()) };
        if self.is_running(&extension.id) {
            return Ok(());
        }
        let mut child = command(&program.entry)
            .current_dir(&extension.folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("couldn't start: {e}"))?;
        let (Some(mut stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
            return Err("couldn't be connected".into());
        };

        let (out, to_send) = sync_channel::<String>(BACKLOG);
        std::thread::spawn(move || {
            // ends, and closes the program's input, when the player lets go
            for line in to_send {
                if stdin.write_all(line.as_bytes()).and_then(|_| stdin.write_all(b"\n")).and_then(|_| stdin.flush()).is_err() {
                    break;
                }
            }
        });
        let (say, heard) = channel();
        std::thread::spawn(move || each_line(stdout, |line| say.send(line).is_ok()));
        let last_words = Arc::new(Mutex::new(String::new()));
        let words = last_words.clone();
        std::thread::spawn(move || {
            each_line(stderr, |line| {
                eprintln!("extension: {line}");
                if let Ok(mut words) = words.lock() {
                    *words = line;
                }
                true
            })
        });

        let line = Line { id: extension.id.clone(), capabilities: program.capabilities.clone(), out };
        let granted: Vec<&str> = line.capabilities.iter().map(|c| c.key()).collect();
        let hello = json!({ "event": "hello", "protocol": PROTOCOL, "version": env!("CARGO_PKG_VERSION"), "capabilities": granted });
        let _ = line.out.try_send(hello.to_string());
        if let Ok(mut lines) = self.lines.lock() {
            lines.push(line.clone());
        }
        self.running.push(Running { line, name: extension.name.clone(), child, heard, last_words });
        Ok(())
    }

    /// Let a program go. It is told, its input closes, and if it is still
    /// there after a moment it is ended.
    pub fn stop(&mut self, id: &str) {
        let (leaving, staying) = std::mem::take(&mut self.running).into_iter().partition(|r| r.line.id == id);
        self.running = staying;
        self.let_go(leaving);
    }

    pub fn stop_all(&mut self) {
        let leaving = std::mem::take(&mut self.running);
        self.let_go(leaving);
    }

    fn let_go(&mut self, leaving: Vec<Running>) {
        if let Ok(mut lines) = self.lines.lock() {
            lines.retain(|l| !leaving.iter().any(|r| r.line.id == l.id));
        }
        let mut children: Vec<Child> = leaving.into_iter().map(|r| r.child).collect();
        let patience = Instant::now() + Duration::from_millis(400);
        while !children.is_empty() {
            let late = Instant::now() > patience;
            children.retain_mut(|child| {
                let gone = matches!(child.try_wait(), Ok(Some(_)) | Err(_));
                if !gone && late {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                !gone && !late
            });
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// What the programs have asked for since last time, and what there is to
    /// say about them.
    pub fn listen(&mut self) -> (Vec<Ask>, Vec<String>) {
        let (mut requests, mut news, mut ended) = (Vec::new(), Vec::new(), Vec::new());
        for r in &self.running {
            for _ in 0..PER_FRAME {
                match r.heard.try_recv() {
                    Ok(line) => {
                        let (id, request) = understand(&line, &r.line.capabilities);
                        match request {
                            Ok(what) => requests.push(Ask { by: r.line.id.clone(), id, what }),
                            Err(why) => self.answer(&r.line.id, &id, json!({ "event": "error", "about": why })),
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        ended.push(r.line.id.clone());
                        let words = r.last_words.lock().map(|w| w.clone()).unwrap_or_default();
                        news.push(if words.is_empty() { format!("{} has stopped", r.name) } else { format!("{} has stopped: {words}", r.name) });
                        break;
                    }
                }
            }
        }
        ended.iter().for_each(|id| self.stop(id));
        (requests, news)
    }

    /// the name to put in front of what an extension says
    pub fn name(&self, id: &str) -> &str {
        self.running.iter().find(|r| r.line.id == id).map_or("", |r| &r.name)
    }

    /// send something to one program only
    pub fn tell(&self, id: &str, event: Value) {
        self.answer(id, &None, event);
    }

    /// the same, with the number of the request it answers
    pub fn answer(&self, by: &str, id: &Option<Value>, mut event: Value) {
        if let Some(id) = id {
            event["id"] = id.clone();
        }
        if let Some(r) = self.running.iter().find(|r| r.line.id == by) {
            let _ = r.line.out.try_send(event.to_string());
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop_all();
    }
}

#[cfg(not(windows))]
fn command(entry: &Path) -> Command {
    Command::new(entry)
}

/// Windows doesn't read a script's first line; python's own launcher does
#[cfg(windows)]
fn command(entry: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut command = if entry.extension().is_some_and(|e| e == "py") { Command::new("py") } else { Command::new(entry) };
    if entry.extension().is_some_and(|e| e == "py") {
        command.arg(entry);
    }
    command.creation_flags(NO_WINDOW);
    command
}

/// the number on a request, and the request or what is wrong with it
fn understand(line: &str, capabilities: &[Capability]) -> (Option<Value>, Result<Request, String>) {
    let wrong = |e: serde_json::Error| format!("not understood: {e}");
    let said: Value = match serde_json::from_str(line) {
        Ok(said) => said,
        Err(e) => return (None, Err(wrong(e))),
    };
    let id = said.get("id").filter(|id| id.is_number() || id.is_string()).cloned();
    let request = serde_json::from_value::<Request>(said).map_err(wrong).and_then(|request| match request.needs() {
        Some(needed) if !capabilities.contains(&needed) => Err(format!("this needs the capability {}", needed.key())),
        _ => Ok(request),
    });
    (id, request)
}

/// hand on every line until the other end closes or `take` has had enough. A
/// line without end is cut off rather than let fill the memory
fn each_line(from: impl Read, mut take: impl FnMut(String) -> bool) {
    let mut from = BufReader::new(from);
    loop {
        let mut line = Vec::new();
        match from.by_ref().take(LONGEST_LINE).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                let text = String::from_utf8_lossy(&line).trim().to_string();
                if !text.is_empty() && !take(text) {
                    return;
                }
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::extension::Program;
    use std::os::unix::fs::PermissionsExt;

    /// a program made from a shell script, with these capabilities
    fn program(name: &str, script: &str, capabilities: &[Capability]) -> Extension {
        let folder = std::env::temp_dir().join(format!("subarashi-host-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let entry = folder.join("run.sh");
        std::fs::write(&entry, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&entry, std::fs::Permissions::from_mode(0o755)).unwrap();
        Extension {
            id: name.into(),
            name: name.into(),
            version: String::new(),
            folder,
            brings: String::new(),
            program: Some(Program { entry, capabilities: capabilities.to_vec() }),
            actions: Vec::new(),
            problems: Vec::new(),
        }
    }

    /// listen until `enough`, or give up after a few seconds
    fn listen_until(host: &mut Host, enough: impl Fn(&[Request], &[String]) -> bool) -> (Vec<Request>, Vec<String>) {
        let (mut requests, mut news) = (Vec::new(), Vec::new());
        let start = Instant::now();
        while !enough(&requests, &news) && start.elapsed() < Duration::from_secs(5) {
            let (r, n) = host.listen();
            requests.extend(r.into_iter().map(|ask| ask.what));
            news.extend(n);
            std::thread::sleep(Duration::from_millis(5));
        }
        (requests, news)
    }

    #[test]
    fn a_program_hears_events_and_is_heard() {
        let bus = EventBus::new();
        let mut host = Host::new(&bus);
        // answers a play with a jump
        let script = r#"while read -r line; do case "$line" in *'"event":"play"'*) echo '{"do":"seek","to":30}';; esac; done"#;
        host.start(&program("listener", script, &[Capability::Events, Capability::Control])).unwrap();
        bus.emit(&AppEvent::Play { at: 1.0 });
        let (requests, _) = listen_until(&mut host, |r, _| !r.is_empty());
        assert_eq!(requests, [Request::Seek { to: 30.0 }]);
        host.stop("listener");
        assert!(!host.is_running("listener"));
    }

    #[test]
    fn a_program_gets_only_what_it_asked_for() {
        let ask = |line: &str, capabilities: &[Capability]| understand(line, capabilities).1;
        assert_eq!(ask(r#"{"do":"play"}"#, &[Capability::Control]), Ok(Request::Play));
        assert!(ask(r#"{"do":"play"}"#, &[Capability::Events]).unwrap_err().contains("player.control"));
        assert!(ask(r#"{"do":"get","what":"library"}"#, &[Capability::ReadScore]).is_err());
        assert!(ask(r#"{"do":"film","port":1,"width":640,"height":360,"fps":30}"#, &[Capability::Control]).unwrap_err().contains("video.frames"));
        for (said, meant) in [("", None), (r#","sheet_music":false"#, Some(false)), (r#","sheet_music":true"#, Some(true))] {
            let film = format!(r#"{{"do":"film","port":1,"width":640,"height":360,"fps":30{said}}}"#);
            assert!(matches!(ask(&film, &Capability::ALL), Ok(Request::Film(wants)) if wants.sheet_music == meant));
        }
        assert!(ask(r#"{"do":"set_look","air_effect":"Snow"}"#, &[Capability::Control]).unwrap_err().contains("look.change"));
        assert!(ask(r#"{"do":"say","text":"hi"}"#, &[]).is_ok());
        assert!(ask("nonsense", &Capability::ALL).is_err());
    }

    #[test]
    fn a_numbered_request_keeps_its_number() {
        let (id, request) = understand(r#"{"do":"play","id":7}"#, &[Capability::Control]);
        assert_eq!((id, request), (Some(json!(7)), Ok(Request::Play)));
        let (id, request) = understand(r#"{"do":"dance","id":"a"}"#, &[]);
        assert!(id == Some(json!("a")) && request.is_err());
        // and the number doesn't get in the way of what may hold anything
        let (_, request) = understand(r#"{"do":"set_practice","id":1,"mode":"Rhythm"}"#, &Capability::ALL);
        let Ok(Request::SetPractice(what)) = request else { panic!("{request:?}") };
        assert_eq!(what.get("mode"), Some(&json!("Rhythm")));
    }

    #[test]
    fn a_program_that_fails_is_reported_with_its_reason() {
        let mut host = Host::new(&EventBus::new());
        host.start(&program("broken", "echo 'no such luck' >&2; sleep 0.1; exit 1", &[])).unwrap();
        let (_, news) = listen_until(&mut host, |_, n| !n.is_empty());
        assert_eq!(news, ["broken has stopped: no such luck"]);
        assert!(!host.is_running("broken"));
    }

    #[test]
    fn one_that_will_not_listen_or_leave_holds_nothing_up() {
        let bus = EventBus::new();
        let mut host = Host::new(&bus);
        host.start(&program("stubborn", "trap '' TERM HUP; exec sleep 60", &[Capability::Events])).unwrap();
        let start = Instant::now();
        for i in 0..BACKLOG * 4 {
            bus.emit(&AppEvent::Seek { to: i as f32 });
        }
        assert!(start.elapsed() < Duration::from_secs(1), "the player never waits for a program");
        host.stop("stubborn");
        assert!(start.elapsed() < Duration::from_secs(2), "and ends one that stays");
    }
}
