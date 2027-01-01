//! Runs integrations: programs of their own that the player talks to over
//! their standard input and output, one JSON object to a line.
//!
//! The player writes events, `{"event":"play","at":12.5}`. The program writes
//! requests, `{"do":"seek","to":30}`. Neither side ever waits for the other:
//! a program that stops listening misses events, and the music plays on.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, sync_channel, Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::app::songs::SongEdit;
use crate::events::{AppEvent, EventBus};
use crate::extension::{data_dir, keep, Capability, Extension};
use crate::i18n::say;
use crate::panels::{Mark, Panel};

/// changes when a program written for it would stop working
const PROTOCOL: u32 = 1;
/// events a program may fall behind by before it starts to miss some
const BACKLOG: usize = 2048;
/// longer than any request there is
const LONGEST_LINE: u64 = 64 * 1024;
/// requests taken from one program in one frame
const PER_FRAME: usize = 64;
/// lines kept of what a program had to say
const LOG: usize = 200;
/// notes one request may ask for
pub const MOST_NOTES: usize = 512;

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
    /// from one moment to another, or whole bars, counted from 1
    SetLoop {
        #[serde(default)]
        from: Option<f32>,
        #[serde(default)]
        to: Option<f32>,
        #[serde(default)]
        bars: Option<(usize, usize)>,
    },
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
    /// play the open piece higher or lower, in half steps
    Transpose { by: i8 },
    /// record what you play from here on, or stop doing so
    Record {
        #[serde(default = "yes")]
        on: bool,
    },
    GoHome,
    /// put up a panel, or change the one that is there
    ShowPanel(Panel),
    ClosePanel {
        #[serde(default = "crate::panels::main_panel")]
        panel: String,
    },
    /// a word or two over the falling notes, such as the name of a chord.
    /// Nothing takes it away
    SetLabel {
        #[serde(default)]
        text: String,
        #[serde(default)]
        detail: String,
    },
    /// write beside the falling notes or on the timeline of the open piece.
    /// These replace the ones from before
    SetMarks { marks: Vec<Mark> },
    /// light up keys on the screen, and on a piano that has lights
    LightKeys {
        keys: Vec<u8>,
        /// until the next such request, if it isn't said
        #[serde(default)]
        seconds: Option<f32>,
    },
    /// shapes over the falling notes of the open piece; these replace the ones
    /// from before
    Draw { shapes: Vec<crate::panels::Drawn> },
    /// Dress the whole app in these colours, or in what you chose again if
    /// there are none. They go with the extension, unless `keep` makes them
    /// yours, for which it has to be one that may do everything.
    SetTheme {
        #[serde(default)]
        theme: Option<crate::render::theme::Colours>,
        #[serde(default)]
        keep: bool,
    },
    /// put parts of the app away for as long as the extension is on. These
    /// replace the ones from before; none brings all of them back
    Hide { parts: Vec<String> },
    /// sound notes on the piano, whatever else plays
    PlayNotes { notes: Vec<Tone> },
    StopNotes,
    /// keep something for next time
    Save { key: String, value: Value },
    /// and get it back
    Load { key: String },
    /// change settings of its own
    Set(Map<String, Value>),
    // ---- everything you can do yourself; `app/everything.rs` does these ----
    /// choose a line of the menus, by its id or its name
    Run { command: String },
    /// change any settings
    Change { settings: Map<String, Value> },
    EditPiece {
        piece: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        composer: Option<String>,
    },
    RemovePiece { piece: String },
    /// add one of the pieces that come with the app or an extension
    AddStarter { piece: String },
    /// mark a moment of the open piece: now, if neither is said
    Bookmark {
        #[serde(default)]
        bar: Option<usize>,
        #[serde(default)]
        at: Option<f32>,
        #[serde(default)]
        remove: bool,
    },
    /// do something with what you recorded; the latest is number 1
    UseRecording {
        number: usize,
        #[serde(default)]
        piece: Option<String>,
        action: TakeUse,
    },
    /// while a recording plays back: "you", "both", "piece" or "nothing"
    Hear { what: String },
    /// music, a sound, a picture for the wallpaper, or an extension
    AddFile { path: std::path::PathBuf },
    /// fetch a piano sound, by the name it has in the list, or stop doing so
    DownloadPiano {
        piano: String,
        #[serde(default)]
        stop: bool,
    },
    /// turn another extension on or off, set it up, or have it do something
    UseExtension {
        extension: String,
        #[serde(default)]
        on: Option<bool>,
        #[serde(default)]
        settings: Map<String, Value>,
        #[serde(default)]
        action: Option<String>,
        #[serde(default)]
        choices: Map<String, Value>,
        #[serde(default)]
        piece: Option<String>,
        /// for an action that takes files
        #[serde(default)]
        files: Vec<std::path::PathBuf>,
    },
    /// play on the piano as you do, so that it counts
    PressKeys {
        keys: Vec<u8>,
        #[serde(default = "half_a_second")]
        seconds: f32,
        #[serde(default = "moderate")]
        velocity: f32,
    },
    /// use the window as you do. Places are in points from its top left
    Click {
        x: f32,
        y: f32,
        /// let go there instead: a drag
        #[serde(default)]
        to: Option<(f32, f32)>,
    },
    Point { x: f32, y: f32 },
    Scroll { x: f32, y: f32, down: f32 },
    Type { text: String },
    PressKey { key: String },
    // ---- the Studio; `app/songs.rs` does these ----
    /// one of the songs there, or a copy of a piece
    OpenSong {
        #[serde(default)]
        song: Option<String>,
        #[serde(default)]
        piece: Option<String>,
    },
    NewSong {
        #[serde(default)]
        title: String,
        #[serde(default = "hundred")]
        tempo: f32,
        #[serde(default = "four")]
        beats: u8,
        /// what a beat is: 4 for a quarter note
        #[serde(default = "quarter")]
        unit: u32,
        #[serde(default = "eight")]
        bars: usize,
        #[serde(default)]
        key: Option<String>,
    },
    CloseSong,
    /// all of it one step that can be undone
    EditSong(SongEdit),
    /// choose notes, a stretch or a chord in it; nothing, if none is said
    Pick {
        #[serde(default)]
        notes: Option<Vec<u32>>,
        #[serde(default)]
        from: Option<f64>,
        #[serde(default)]
        to: Option<f64>,
        #[serde(default)]
        chord: Option<f64>,
    },
    /// have a pattern play the chords there, by its id or name; where you are,
    /// if no place is said. To `listen` changes nothing
    PlayPattern {
        pattern: String,
        #[serde(default)]
        from: Option<f64>,
        #[serde(default)]
        to: Option<f64>,
        #[serde(default)]
        hands: String,
        #[serde(default)]
        listen: bool,
    },
    /// as a .mid or a .wav
    ExportSong {
        path: std::path::PathBuf,
        #[serde(default)]
        replace: bool,
    },
    /// film a piece for a program listening on `port` of this computer; see
    /// `film.rs` for what is sent there
    Film(FilmRequest),
    /// show a short message
    Say { text: String },
    /// ask how something stands; the answer comes as an event. The score and
    /// the recordings may be of another piece than the open one
    Get {
        what: Topic,
        #[serde(default)]
        piece: Option<String>,
        /// of the Studio, with every note
        #[serde(default = "yes")]
        notes: bool,
    },
}

/// a note an extension plays, in seconds from now
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub pitch: u8,
    #[serde(default)]
    pub at: f32,
    #[serde(default = "a_second")]
    pub length: f32,
    /// 0..1
    #[serde(default = "moderate")]
    pub velocity: f32,
}

fn yes() -> bool {
    true
}

fn a_second() -> f32 {
    1.0
}

fn half_a_second() -> f32 {
    0.5
}

fn hundred() -> f32 {
    100.0
}

fn four() -> u8 {
    4
}

fn quarter() -> u32 {
    4
}

fn eight() -> usize {
    8
}

fn moderate() -> f32 {
    0.7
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
    /// what you recorded of a piece
    Recordings,
    /// every line of the menus
    Commands,
    /// every setting, and what it can be set to
    Settings,
    Extensions,
    /// pieces that could be added
    Starters,
    /// pianos that could be downloaded
    Pianos,
    /// of the window, as a file
    Picture,
    /// the song on the workbench of the Studio
    Studio,
    /// all the songs there
    Songs,
    /// what can play the chords of a song
    Patterns,
}

/// what can be done with a recording
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TakeUse {
    Play,
    MakePiece,
    Delete,
}

impl Request {
    /// one of those for an extension that may do whatever you can
    pub fn is_everything(&self) -> bool {
        self.needs() == Some(Capability::Everything)
    }

    /// one about the songs in the Studio
    pub fn is_for_the_studio(&self) -> bool {
        matches!(self.needs(), Some(Capability::ReadSongs | Capability::ChangeSongs))
    }

    /// what the program must have asked for in its manifest
    fn needs(&self) -> Option<Capability> {
        match self {
            Request::Play | Request::Pause | Request::Seek { .. } | Request::Open { .. } | Request::SetSpeed { .. } => Some(Capability::Control),
            Request::SetLoop { .. } | Request::ClearLoop | Request::SetPractice(_) | Request::Transpose { .. } | Request::Record { .. } | Request::GoHome => Some(Capability::Control),
            Request::ShowPanel(_) | Request::ClosePanel { .. } => Some(Capability::Panel),
            Request::SetLabel { .. } | Request::SetMarks { .. } | Request::LightKeys { .. } | Request::Draw { .. } => Some(Capability::Mark),
            Request::PlayNotes { .. } | Request::StopNotes => Some(Capability::Sound),
            // what is its own is its own
            Request::Save { .. } | Request::Load { .. } | Request::Set(_) => None,
            // what you chose yourself is only replaced by one that may do that
            Request::SetTheme { keep: true, .. } => Some(Capability::Everything),
            Request::SetLook(_) | Request::SetTheme { .. } | Request::Hide { .. } | Request::Get { what: Topic::Look, .. } => Some(Capability::Look),
            Request::Film(_) => Some(Capability::Film),
            Request::Get { what: Topic::Studio | Topic::Songs | Topic::Patterns, .. } | Request::ExportSong { .. } => Some(Capability::ReadSongs),
            Request::OpenSong { .. } | Request::NewSong { .. } | Request::CloseSong | Request::EditSong(_) | Request::Pick { .. } | Request::PlayPattern { .. } => Some(Capability::ChangeSongs),
            Request::AddPiece { .. } => Some(Capability::AddPieces),
            Request::Say { .. } => None,
            Request::Get { what: Topic::State, .. } => Some(Capability::Events),
            Request::Get { what: Topic::Library | Topic::Recordings, .. } => Some(Capability::ReadLibrary),
            Request::Get { what: Topic::Score, .. } => Some(Capability::ReadScore),
            Request::Get { what: Topic::Commands | Topic::Settings | Topic::Extensions | Topic::Starters | Topic::Pianos | Topic::Picture, .. } => Some(Capability::Everything),
            Request::Run { .. } | Request::Change { .. } | Request::AddFile { .. } | Request::DownloadPiano { .. } | Request::UseExtension { .. } => Some(Capability::Everything),
            Request::EditPiece { .. } | Request::RemovePiece { .. } | Request::AddStarter { .. } | Request::Bookmark { .. } => Some(Capability::Everything),
            Request::UseRecording { .. } | Request::Hear { .. } | Request::PressKeys { .. } => Some(Capability::Everything),
            Request::Click { .. } | Request::Point { .. } | Request::Scroll { .. } | Request::Type { .. } | Request::PressKey { .. } => Some(Capability::Everything),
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

type Log = Arc<Mutex<VecDeque<String>>>;

fn write_down(log: &Log, line: String) {
    if let Ok(mut log) = log.lock() {
        if log.len() == LOG {
            log.pop_front();
        }
        log.push_back(line);
    }
}

#[derive(Default)]
pub struct Host {
    running: Vec<Running>,
    /// shared with the event bus, which writes to everyone who listens
    lines: Arc<Mutex<Vec<Line>>>,
    /// what each program wrote to its error output, and what it asked for that
    /// couldn't be done. Kept after it has stopped, when it is needed most
    logs: HashMap<String, Log>,
}

impl AppEvent {
    /// what a program must have asked for to be told
    fn needs(&self) -> Capability {
        match self {
            AppEvent::NoteOn { .. } | AppEvent::NoteOff { .. } => Capability::Notes,
            AppEvent::KeyDown { .. } | AppEvent::KeyUp { .. } | AppEvent::Pedal { .. } => Capability::Keys,
            AppEvent::StudioOpened { .. } | AppEvent::StudioChanged { .. } | AppEvent::StudioPicked { .. } | AppEvent::StudioClosed => Capability::ReadSongs,
            _ => Capability::Events,
        }
    }
}

impl Host {
    pub fn new(bus: &EventBus) -> Self {
        let host = Host::default();
        let lines = host.lines.clone();
        bus.subscribe(Arc::new(move |event| {
            // everyone is told as they are let go of
            if matches!(event, AppEvent::Shutdown) {
                return;
            }
            let wanted = event.needs();
            let Ok(lines) = lines.lock() else { return };
            let mut listeners = lines.iter().filter(|l| wanted.is_among(&l.capabilities)).peekable();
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

    fn someone_has(&self, capability: Capability) -> bool {
        self.running.iter().any(|r| capability.is_among(&r.line.capabilities))
    }

    /// is anyone following note by note?
    pub fn follows_notes(&self) -> bool {
        self.someone_has(Capability::Notes)
    }

    /// does anyone want to know what happens in the Studio?
    pub fn follows_studio(&self) -> bool {
        self.someone_has(Capability::ReadSongs)
    }

    /// is anyone listening to what you play?
    pub fn follows_keys(&self) -> bool {
        self.someone_has(Capability::Keys)
    }

    /// what there is to read about a program, the latest last
    pub fn log(&self, id: &str) -> Vec<String> {
        self.logs.get(id).and_then(|log| log.lock().ok().map(|log| log.iter().cloned().collect())).unwrap_or_default()
    }

    /// it asked for something that couldn't be done
    pub fn complain(&mut self, id: &str, what: String) {
        write_down(self.logs.entry(id.to_string()).or_default(), what);
    }

    /// Run its program. It is told how its own settings stand.
    pub fn start(&mut self, extension: &Extension, settings: Map<String, Value>) -> Result<(), String> {
        let Some(program) = &extension.program else { return Err(say("has nothing to run").into()) };
        if self.is_running(&extension.id) {
            return Ok(());
        }
        let data = data_dir(&extension.id);
        let mut tried = Err(std::io::ErrorKind::NotFound.into());
        for mut way in ways_to_run(&program.entry) {
            way.current_dir(&extension.folder)
                .env("UTAKEY_DATA", &data)
                // python would hold on to what it prints, leave files behind,
                // and on Windows read and write in an alphabet of its own
                .env("PYTHONUNBUFFERED", "1")
                .env("PYTHONDONTWRITEBYTECODE", "1")
                .env("PYTHONUTF8", "1");
            tried = way.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
            if !tried.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
                break;
            }
        }
        let mut child = tried.map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound if is_python(&program.entry) => say("needs Python 3.8 or later, which is free at python.org").to_string(),
            _ => crate::say!("couldn't start: {error}", error = e),
        })?;
        let (Some(mut stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
            return Err(say("couldn't be connected").into());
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
        let log: Log = Log::default();
        self.logs.insert(extension.id.clone(), log.clone());
        std::thread::spawn(move || {
            each_line(stderr, |line| {
                eprintln!("extension: {line}");
                write_down(&log, line.clone());
                if let Ok(mut words) = words.lock() {
                    *words = line;
                }
                true
            })
        });

        let line = Line { id: extension.id.clone(), capabilities: program.capabilities.clone(), out };
        let granted: Vec<&str> = line.capabilities.iter().map(|c| c.key()).collect();
        let hello = json!({ "event": "hello", "protocol": PROTOCOL, "version": env!("CARGO_PKG_VERSION"), "capabilities": granted, "settings": settings, "data": data });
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
        let patience = Instant::now() + Duration::from_millis(400);
        // its input closes here, which is another way to notice
        let mut leaving: Vec<(String, Child, Receiver<String>)> = leaving
            .into_iter()
            .map(|r| {
                let _ = r.line.out.try_send(json!({ "event": "shutdown" }).to_string());
                (r.line.id, r.child, r.heard)
            })
            .collect();
        while !leaving.is_empty() {
            let late = Instant::now() > patience;
            leaving.retain_mut(|(id, child, heard)| {
                let gone = matches!(child.try_wait(), Ok(Some(_)) | Err(_));
                if !gone && late {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                // what it wants to keep it may still say, but nothing else
                let last = if gone || late { Duration::from_millis(50) } else { Duration::ZERO };
                while Instant::now() < patience + 2 * last {
                    let Ok(line) = heard.recv_timeout(last) else { break };
                    if let (_, Ok(Request::Save { key, value })) = understand(&line, &[]) {
                        let _ = keep(id, &key, value);
                    }
                }
                !gone && !late
            });
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// What the programs have asked for since last time, and what there is to
    /// say about them.
    pub fn listen(&mut self) -> (Vec<Ask>, Vec<String>) {
        let (mut requests, mut news, mut ended, mut wrong) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for r in &self.running {
            for _ in 0..PER_FRAME {
                match r.heard.try_recv() {
                    Ok(line) => {
                        let (id, request) = understand(&line, &r.line.capabilities);
                        match request {
                            Ok(what) => requests.push(Ask { by: r.line.id.clone(), id, what }),
                            Err(why) => {
                                self.answer(&r.line.id, &id, json!({ "event": "error", "about": why }));
                                wrong.push((r.line.id.clone(), why));
                            }
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        ended.push(r.line.id.clone());
                        let words = r.last_words.lock().map(|w| w.clone()).unwrap_or_default();
                        news.push(if words.is_empty() { crate::say!("{extension} has stopped", extension = r.name) } else { crate::say!("{extension} has stopped: {message}", extension = r.name, message = words) });
                        break;
                    }
                }
            }
        }
        wrong.into_iter().for_each(|(id, why)| self.complain(&id, why));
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

fn is_python(entry: &Path) -> bool {
    entry.extension().is_some_and(|e| e.eq_ignore_ascii_case("py"))
}

/// how to run a program, the best way first
#[cfg(not(windows))]
fn ways_to_run(entry: &Path) -> Vec<Command> {
    vec![Command::new(entry)]
}

/// Windows doesn't read a script's first line; python's own launcher does. Not
/// every python brings it along
#[cfg(windows)]
fn ways_to_run(entry: &Path) -> Vec<Command> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut ways = if is_python(entry) { vec![Command::new("py"), Command::new("python")] } else { vec![Command::new(entry)] };
    for way in &mut ways {
        if is_python(entry) {
            way.arg(entry);
        }
        way.creation_flags(NO_WINDOW);
    }
    ways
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
        Some(needed) if !needed.is_among(capabilities) => Err(format!("this needs the capability {}", needed.key())),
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
        let folder = std::env::temp_dir().join(format!("utakey-host-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let entry = folder.join("run.sh");
        std::fs::write(&entry, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&entry, std::fs::Permissions::from_mode(0o755)).unwrap();
        Extension {
            id: name.into(),
            name: name.into(),
            folder,
            program: Some(Program { entry, capabilities: capabilities.to_vec(), online: false }),
            ..Default::default()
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
        host.start(&program("listener", script, &[Capability::Events, Capability::Control]), Map::new()).unwrap();
        bus.emit(&AppEvent::Play { at: 1.0 });
        let (requests, _) = listen_until(&mut host, |r, _| !r.is_empty());
        assert_eq!(requests, [Request::Seek { to: 30.0 }]);
        host.stop("listener");
        assert!(!host.is_running("listener"));
    }

    #[test]
    fn a_program_is_told_only_what_it_follows() {
        let bus = EventBus::new();
        let mut host = Host::new(&bus);
        // one written before there were keys to follow, and one that does
        let echo = r#"while read -r line; do case "$line" in *key_down*) echo '{"do":"say","text":"key"}';; *'"play"'*) echo '{"do":"say","text":"play"}';; esac; done"#;
        host.start(&program("old", echo, &[Capability::Events]), Map::new()).unwrap();
        bus.emit(&AppEvent::KeyDown { pitch: 60, velocity: 0.5 });
        bus.emit(&AppEvent::Play { at: 0.0 });
        let (heard, _) = listen_until(&mut host, |r, _| !r.is_empty());
        assert_eq!(heard, [Request::Say { text: "play".into() }]);
        host.stop("old");
        host.start(&program("new", echo, &[Capability::Keys]), Map::new()).unwrap();
        bus.emit(&AppEvent::Play { at: 0.0 });
        bus.emit(&AppEvent::KeyDown { pitch: 60, velocity: 0.5 });
        let (heard, _) = listen_until(&mut host, |r, _| !r.is_empty());
        assert_eq!(heard, [Request::Say { text: "key".into() }]);
    }

    #[test]
    fn a_program_knows_its_settings_and_its_folder() {
        let mut host = Host::new(&EventBus::new());
        let script = r#"read -r hello; case "$hello" in *'"goal":20'*) [ -d "$UTAKEY_DATA" ] && echo '{"do":"say","text":"yes"}';; esac; cat >/dev/null"#;
        let settings = Map::from_iter([("goal".to_string(), json!(20))]);
        host.start(&program("settled", script, &[]), settings).unwrap();
        let (heard, _) = listen_until(&mut host, |r, _| !r.is_empty());
        assert_eq!(heard.len(), 1);
        let _ = std::fs::remove_dir(data_dir("settled"));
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
        assert!(ask(r#"{"do":"save","key":"a","value":[1]}"#, &[]).is_ok());
        assert!(ask(r#"{"do":"light_keys","keys":[60]}"#, &[Capability::Panel]).unwrap_err().contains("music.mark"));
        let Ok(Request::PlayNotes { notes }) = ask(r#"{"do":"play_notes","notes":[{"pitch":60},{"pitch":64,"at":0.5}]}"#, &[Capability::Sound]) else { panic!() };
        assert_eq!((notes[0].length, notes[1].at), (1.0, 0.5));
        let panel = r#"{"do":"show_panel","id":3,"title":"Hi","blocks":[{"type":"text","text":"a"},{"type":"buttons","buttons":[{"id":"go","label":"Go"}]}]}"#;
        assert!(matches!(ask(panel, &[Capability::Panel]), Ok(Request::ShowPanel(p)) if p.blocks.len() == 2 && p.panel == "main"));
        assert!(ask("nonsense", &Capability::ALL).is_err());
        assert_eq!(ask(r#"{"do":"record"}"#, &[Capability::Control]), Ok(Request::Record { on: true }));
        assert!(ask(r#"{"do":"get","what":"recordings"}"#, &[Capability::ReadScore]).unwrap_err().contains("library.read"));
    }

    #[test]
    fn the_guide_tells_the_truth() {
        let guide = include_str!("../examples/README.md");
        let asked: Vec<&str> = guide.lines().filter(|l| l.starts_with(r#"{"do""#)).collect();
        assert!(asked.len() > 25);
        for line in asked {
            let (_, request) = understand(line, &Capability::ALL);
            assert!(request.is_ok(), "{line}: {request:?}");
        }
        for capability in Capability::ALL {
            assert!(guide.contains(&format!("| `{}` |", capability.key())), "{} isn't explained", capability.key());
        }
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
        host.start(&program("broken", "echo 'dance'; echo 'no such luck' >&2; sleep 0.1; exit 1", &[]), Map::new()).unwrap();
        let (_, news) = listen_until(&mut host, |_, n| !n.is_empty());
        assert_eq!(news, ["broken has stopped: no such luck"]);
        assert!(!host.is_running("broken"));
        // and both of its troubles can still be read
        let log = host.log("broken");
        assert!(log.len() == 2 && log.iter().any(|l| l == "no such luck") && log.iter().any(|l| l.starts_with("not understood")), "{log:?}");
    }

    #[test]
    fn the_last_thing_a_program_keeps_is_kept() {
        let mut host = Host::new(&EventBus::new());
        // on its way out it keeps one thing, and tries something else
        let script = r#"while read -r line; do case "$line" in *shutdown*) sleep 0.1; echo '{"do":"play"}'; echo '{"do":"save","key":"played","value":7}'; exit;; esac; done"#;
        host.start(&program("leaving", script, &[]), Map::new()).unwrap();
        host.stop("leaving");
        assert_eq!(crate::extension::kept("leaving", "played"), json!(7));
        assert!(host.listen().0.is_empty());
        std::fs::remove_dir_all(data_dir("leaving")).unwrap();
    }

    #[test]
    fn one_that_will_not_listen_or_leave_holds_nothing_up() {
        let bus = EventBus::new();
        let mut host = Host::new(&bus);
        host.start(&program("stubborn", "trap '' TERM HUP; exec sleep 60", &[Capability::Events]), Map::new()).unwrap();
        let start = Instant::now();
        for i in 0..BACKLOG * 4 {
            bus.emit(&AppEvent::Seek { to: i as f32 });
        }
        assert!(start.elapsed() < Duration::from_secs(1), "the player never waits for a program");
        host.stop("stubborn");
        assert!(start.elapsed() < Duration::from_secs(2), "and ends one that stays");
    }
}
