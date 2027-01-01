//! Runs the app by itself, for checking how it looks and behaves. Everything
//! here is driven by environment variables and idle without them.
//!
//!   UTAKEY_SHOT=/path.png      write a picture and quit
//!   UTAKEY_FRAMES=90           after this many frames (12)
//!   UTAKEY_SECONDS=1.7         or after this long, however many that is
//!   UTAKEY_STRIP=1.2,1.5       every frame between these two moments, sixty
//!                                 to the second, as path-001.png and so on
//!   UTAKEY_PACE=0.1            movements of the controls at a tenth of the
//!                                 speed, or none at all with 0
//!   UTAKEY_SIZE=1440x900       window size
//!   UTAKEY_PLAYER=1            start in the player, playing
//!   UTAKEY_SEEK=60             from here
//!   UTAKEY_OPEN=id             open a piece from the library
//!   UTAKEY_IMPORT=a.mid,b.mid  add files first
//!   UTAKEY_EXTENSION=folder    add an extension first
//!   UTAKEY_DROP="2=a.mid"      a file dropped on the window, by the clock
//!   UTAKEY_PANE=look           with Settings open at this section
//!   UTAKEY_PIANOS=http://127.0.0.1:8000,28544
//!                                 pianos come from here and are this large
//!   UTAKEY_SLOW=30             take this many milliseconds longer for a frame,
//!                                 like a weaker computer
//!   UTAKEY_MODE=melody         melody, rhythm or recital
//!   UTAKEY_AUTOPILOT=1         play the notes melody mode waits for
//!   UTAKEY_INPUT="1=60+,2=60-" keys going down and up, by the clock; P is
//!                                 the sustain pedal
//!   UTAKEY_MIDI="1=90 3c 64,1.5=b0 40 7f"
//!                                 bytes as a MIDI keyboard sends them
//!   UTAKEY_PLACE=piano         Home shows this place
//!   UTAKEY_DARK=1              the computer itself is set to dark
//!   UTAKEY_KEYS="1=Q+;2=Q-;3=Space;4=Escape;5='canon'"
//!                                 the typing keyboard: + down, - up, neither
//!                                 for both, and text in quotes
//!   UTAKEY_BUTTONS=close       the buttons that a window has on Windows, with
//!                                 the mouse on this one; 1 for none of them
//!   UTAKEY_MAC_IME="1=mark:かの;2=commit:カノ"
//!                                 on a Mac, the calls an input method makes;
//!                                 key:k sends a real key through it, with
//!                                 opt-, ctrl- or cmd- before its name
//!   UTAKEY_MAC_INPUT=ja         on a Mac, use this input source for the test
//!   UTAKEY_STILL="1920x1080,12.5"
//!                                 the picture is this moment of a film, with
//!                                 the name of the piece if UTAKEY_TITLE=1;
//!                                 UTAKEY_SHEET=0 or 1 for the sheet music
//!   UTAKEY_MOUSE="1=700,400;1.2=700,400+;1.4=700,400-;2=700,400~-300"
//!                                 the mouse moving, pressing, letting go
//!                                 and scrolling, by the clock

use std::path::PathBuf;

use macroquad::prelude::*;

use crate::app::{App, Place, Screen};
use crate::film::{Film, Order};
use crate::input::{Input, InputNote};
use crate::keys;
use crate::pane::{Pane, Tab};
use crate::practice::PracticeMode;
use crate::ui::{Pointer, Ui};

fn var(name: &str) -> Option<String> {
    std::env::var(format!("UTAKEY_{name}")).ok()
}

/// is the app running by itself, for a picture?
pub fn is_running() -> bool {
    var("SHOT").is_some()
}

/// Where a test keeps the pianos to download, and how large they are there.
/// Only ever on this computer
pub fn pianos_from() -> Option<(String, u64)> {
    let from = var("PIANOS").filter(|from| from.starts_with("http://127.0.0.1:"))?;
    let (host, bytes) = from.split_once(',')?;
    Some((host.into(), bytes.parse().ok()?))
}

/// the window size asked for
pub fn size() -> Option<(i32, i32)> {
    let size = var("SIZE")?;
    let (w, h) = size.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mouse {
    Move,
    Down,
    Up,
    Wheel(f32),
}

#[derive(Clone, Debug, PartialEq)]
enum Typing {
    Down(KeyCode),
    Up(KeyCode),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
enum MacIme {
    Mark(String),
    Commit(String),
    Cancel,
    Key { code: u16, modifiers: u8 },
}

#[derive(Default)]
pub struct Harness {
    shot: Option<String>,
    frames: u32,
    seconds: Option<f32>,
    strip: Option<(f32, f32)>,
    pace: f32,
    /// when this frame began, and how long the others took to make
    began: Option<std::time::Instant>,
    took: Vec<f32>,
    /// and from the beginning of each to that of the next
    apart: Vec<f32>,
    frame: u32,
    clock: f32,
    keys: Vec<(f32, Input)>,
    bytes: Vec<(f32, Vec<u8>)>,
    mouse: Vec<(f32, Vec2, Mouse)>,
    pointer: Pointer,
    drops: Vec<(f32, PathBuf)>,
    typing: Vec<(f32, Typing)>,
    key_script: bool,
    mac_ime: Vec<(f32, MacIme)>,
    keys_down: Vec<KeyCode>,
    autopilot: bool,
    waiting_since: Option<f32>,
    release_at: Option<f32>,
    /// pictures in the strip so far
    taken: u32,
}

impl Harness {
    pub fn new() -> Self {
        #[cfg(target_os = "macos")]
        if let Some(input) = var("MAC_INPUT") {
            let id = match input.as_str() {
                "ja" => "com.apple.inputmethod.Kotoeri.RomajiTyping.Japanese",
                "us" => "com.apple.keylayout.US",
                other => other,
            };
            if !crate::window::select_input_source(id) {
                eprintln!("mac input source {id} was not selected");
            }
        }
        Harness {
            shot: var("SHOT"),
            frames: var("FRAMES").and_then(|n| n.parse().ok()).unwrap_or(12),
            seconds: var("SECONDS").and_then(|n| n.parse().ok()),
            strip: var("STRIP").and_then(|s| s.split_once(',').and_then(|(from, to)| Some((from.trim().parse().ok()?, to.trim().parse().ok()?)))),
            pace: var("PACE").and_then(|n| n.parse().ok()).unwrap_or(1.0),
            keys: var("INPUT").map(|s| read_keys(&s)).unwrap_or_default(),
            bytes: var("MIDI").map(|s| read_bytes(&s)).unwrap_or_default(),
            mouse: var("MOUSE").map(|s| read_mouse(&s)).unwrap_or_default(),
            drops: var("DROP").iter().flat_map(|s| s.split(';')).filter_map(|one| one.split_once('=').and_then(|(at, path)| Some((at.parse().ok()?, path.into())))).collect(),
            typing: var("KEYS").map(|s| read_typing(&s)).unwrap_or_default(),
            key_script: var("KEYS").is_some(),
            mac_ime: var("MAC_IME").map(|s| read_mac_ime(&s)).unwrap_or_default(),
            pointer: Pointer { at: vec2(-10.0, -10.0), ..Default::default() },
            autopilot: var("AUTOPILOT").is_some(),
            ..Default::default()
        }
    }

    pub fn set_up(&self, app: &mut App, pane: &mut Pane) {
        for path in var("IMPORT").iter().flat_map(|list| list.split(',')) {
            match app.import_music(std::path::Path::new(path.trim())) {
                Ok(id) => eprintln!("imported {path} as {id}"),
                Err(why) => eprintln!("{why}"),
            }
        }
        if let Some(folder) = var("EXTENSION") {
            if let Err(why) = app.add_extension(std::path::Path::new(&folder)) {
                eprintln!("{why}");
            }
        }
        if let Some(mode) = var("MODE") {
            app.settings.practice_mode = match mode.trim() {
                "melody" => PracticeMode::Melody,
                "rhythm" => PracticeMode::Rhythm,
                "recital" => PracticeMode::Recital,
                _ => PracticeMode::Watch,
            };
            app.apply_practice_setup();
        }
        if let Some(id) = var("OPEN") {
            if let Err(why) = app.open_piece(id.trim()) {
                eprintln!("{why}");
            }
        } else if var("PLAYER").is_some() {
            app.screen = Screen::Player;
            app.play();
        }
        match var("PLACE").as_deref() {
            Some("piano") => app.show_place(Place::Piano),
            Some("studio") => app.show_place(Place::Studio),
            _ => {}
        }
        // a piece by its id becomes a song; "new" is an empty one
        match var("SONG").as_deref() {
            None => {}
            Some("new") => _ = app.new_song(),
            Some(piece) => {
                if let Err(why) = app.piece_to_song(piece) {
                    eprintln!("{why}");
                }
            }
        }
        if let Some(at) = var("SEEK").and_then(|s| s.parse().ok()) {
            app.seek(at);
        }
        if let Some(tab) = var("PANE").and_then(|name| Tab::called(name.trim())) {
            pane.open(tab);
        }
    }

    /// write one frame of a film instead of the window, if that was asked
    pub fn still(&self, app: &mut App, ui: &Ui) -> bool {
        let (Some(path), Some(what)) = (&self.shot, var("STILL")) else { return false };
        let Some(((w, h), at)) = what.split_once(',').and_then(|(size, at)| Some((size.split_once('x')?, at))) else { return false };
        let (Ok(width), Ok(height), Ok(at)) = (w.parse(), h.parse(), at.parse()) else { return false };
        let order = Order { width, height, fps: 60, title: var("TITLE").is_some(), sheet_music: var("SHEET").map(|on| on != "0"), part: None };
        let piece = app.song.piece_id.clone();
        match app.subject(&piece).and_then(|subject| Film::new(subject, &order)) {
            Ok(mut film) => {
                for i in (0..20).rev() {
                    film.still(at - i as f32 / 60.0, &ui.fonts);
                }
                let began = std::time::Instant::now();
                for i in 0..60 {
                    film.still(at + i as f32 / 60.0, &ui.fonts);
                }
                eprintln!("still: 60 frames in {:?}", began.elapsed());
                film.still(at, &ui.fonts).export_png(path);
            }
            Err(why) => eprintln!("{why}"),
        }
        true
    }

    /// Writing pictures takes far longer than a frame should: while it does,
    /// every frame counts as a sixtieth of a second.
    pub fn step(&self) -> Option<f32> {
        self.strip.map(|_| 1.0 / 60.0)
    }

    pub fn pace(&self) -> f32 {
        self.pace
    }

    pub fn began(&mut self) {
        if let Some(ms) = var("SLOW").filter(|_| self.shot.is_some()).and_then(|ms| ms.parse().ok()) {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
        let now = self.shot.is_some().then(std::time::Instant::now);
        self.apart.extend(self.began.zip(now).map(|(before, now)| (now - before).as_secs_f32() * 1000.0));
        self.began = now;
    }

    /// the real mouse, or the scripted one (and scripted keys) for a picture
    pub fn pointer(&mut self, dt: f32) -> Pointer {
        self.clock += dt;
        if self.shot.is_none() {
            return Pointer::real();
        }
        self.pointer.wheel = 0.0;
        let mut letters = String::new();
        // like the mouse, one thing a frame
        if self.typing.first().is_some_and(|t| t.0 <= self.clock) {
            match self.typing.remove(0).1 {
                Typing::Down(key) => self.keys_down.push(key),
                Typing::Up(key) => self.keys_down.retain(|k| *k != key),
                Typing::Text(text) => letters = text,
            }
        }
        if self.key_script {
            keys::play(self.keys_down.clone(), letters);
        }
        // the input method's own calls, before the frame's letters are read
        while self.mac_ime.first().is_some_and(|t| t.0 <= self.clock) {
            match self.mac_ime.remove(0).1 {
                MacIme::Mark(text) => feign_marked(&text),
                MacIme::Commit(text) => feign_commit(&text),
                MacIme::Cancel => feign_cancel(),
                MacIme::Key { code, modifiers } => feign_key(code, modifiers),
            }
        }
        // one thing at a time, so a press and its release are never one frame
        if self.mouse.first().is_some_and(|m| m.0 <= self.clock) {
            let (_, at, what) = self.mouse.remove(0);
            self.pointer.at = at;
            match what {
                Mouse::Move => {}
                Mouse::Down => self.pointer.down = true,
                Mouse::Up => self.pointer.down = false,
                Mouse::Wheel(by) => self.pointer.wheel = by,
            }
        }
        self.pointer
    }

    pub fn press_keys(&mut self, app: &mut App) {
        while self.keys.first().is_some_and(|k| k.0 <= self.clock) {
            app.input.push(self.keys.remove(0).1);
        }
        while self.bytes.first().is_some_and(|b| b.0 <= self.clock) {
            app.input.hear(&self.bytes.remove(0).1);
        }
        if !self.autopilot {
            return;
        }
        // a human sort of pause, then the keys it waits for, then up again
        let waiting = app.practice.expected_pitches(app.position());
        if waiting.is_empty() {
            self.waiting_since = None;
        } else {
            let since = *self.waiting_since.get_or_insert(self.clock);
            if self.clock - since > 0.18 && self.release_at.is_none() {
                for pitch in waiting {
                    app.input.push_local(InputNote { pitch, vel: 92, on: true });
                }
                self.release_at = Some(self.clock + 0.35);
            }
        }
        if self.release_at.is_some_and(|at| self.clock >= at) {
            for pitch in app.practice.held_pitches() {
                app.input.push_local(InputNote { pitch, vel: 0, on: false });
            }
            (self.release_at, self.waiting_since) = (None, None);
        }
    }

    /// what was let go over the window by now
    pub fn dropped(&mut self) -> Vec<PathBuf> {
        let clock = self.clock;
        self.drops.extract_if(.., |(at, _)| *at <= clock).map(|(_, path)| path).collect()
    }

    /// take the picture when its time has come; true when that was all
    pub fn finished(&mut self, app: &App) -> bool {
        self.frame += 1;
        let Some(path) = &self.shot else { return false };
        if let Some(began) = self.began {
            // with everything handed over to the graphics chip
            crate::render::gfx::let_go();
            // SAFETY: called from the drawing thread, between frames' begin and end
            unsafe { get_internal_gl() }.flush();
            self.took.push(began.elapsed().as_secs_f32() * 1000.0);
        }
        if let Some((from, to)) = self.strip {
            if self.clock >= from {
                self.taken += 1;
                photograph(&path.replace(".png", &format!("-{:03}.png", self.taken)));
            }
            if self.clock < to {
                return false;
            }
        } else if self.seconds.map_or(self.frame < self.frames, |s| self.clock < s) {
            return false;
        }
        photograph(path);
        // the first second is spent on getting ready
        for (what, times) in [("made in", &mut self.took), ("shown every", &mut self.apart)] {
            let mut times = times.split_off(times.len().min(60));
            times.sort_by(f32::total_cmp);
            if let Some(last) = times.last() {
                let late = times.iter().filter(|ms| **ms > 25.0).count();
                eprintln!("frames: {} {what} {:.1} ms, {:.1} for one in twenty, {last:.1} at worst, {late} over 25", times.len(), times[times.len() / 2], times[times.len() * 19 / 20]);
            }
        }
        let pass = &app.practice.pass;
        eprintln!(
            "state: screen={} pos={:.2} playing={} wall={:.2} hits={} misses={} extras={} waiting={:?} held={:?} loop={:?} laps={} counting={:?} fps={} notice={:?}",
            if app.screen == Screen::Player { "player" } else { "home" },
            app.position(),
            app.is_playing(),
            self.clock,
            pass.hits,
            pass.misses,
            pass.extras,
            app.practice.waiting_on,
            app.practice.held_pitches(),
            app.loop_region(),
            app.audio.clock.laps(),
            app.counting().map(|c| c.0),
            get_fps(),
            app.notice().map(|n| n.text.to_string()),
        );
        true
    }
}

fn photograph(path: &str) {
    let mut picture = get_screen_data();
    // see-through paint leaves its mark on the alpha the window ignores
    picture.bytes.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
    picture.export_png(path);
}

/// "1.5=60+64+,2=60-64-", and P for the pedal
fn read_keys(text: &str) -> Vec<(f32, Input)> {
    let mut out = Vec::new();
    for (time, keys) in text.split(',').filter_map(|part| part.split_once('=')) {
        let Ok(time) = time.trim().parse::<f32>() else { continue };
        for key in keys.trim().split_inclusive(['+', '-']) {
            let (what, on) = (key.trim_end_matches(['+', '-']), key.ends_with('+'));
            if what == "P" {
                out.push((time, Input::Pedal(if on { 127 } else { 0 })));
            } else if let Ok(pitch) = what.parse() {
                out.push((time, Input::Key(InputNote { pitch, vel: if on { 92 } else { 0 }, on })));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// "1=90 3c 64,1.5=b0 40 7f"
fn read_bytes(text: &str) -> Vec<(f32, Vec<u8>)> {
    let read = |part: &str| {
        let (time, bytes) = part.split_once('=')?;
        Some((time.trim().parse().ok()?, bytes.split_whitespace().map(|b| u8::from_str_radix(b, 16).ok()).collect::<Option<_>>()?))
    };
    text.split(',').filter_map(read).collect()
}

#[cfg(target_os = "macos")]
fn feign_marked(text: &str) {
    crate::window::feign_ime_marked(text);
}

#[cfg(not(target_os = "macos"))]
fn feign_marked(_: &str) {}

#[cfg(target_os = "macos")]
fn feign_commit(text: &str) {
    crate::window::feign_ime_commit(text);
}

#[cfg(not(target_os = "macos"))]
fn feign_commit(_: &str) {}

#[cfg(target_os = "macos")]
fn feign_cancel() {
    crate::window::feign_ime_cancel();
}

#[cfg(not(target_os = "macos"))]
fn feign_cancel() {}

#[cfg(target_os = "macos")]
fn feign_key(code: u16, modifiers: u8) {
    crate::window::feign_key(code, modifiers);
}

#[cfg(not(target_os = "macos"))]
fn feign_key(_: u16, _: u8) {}

fn mac_key(name: &str) -> Option<(u16, u8)> {
    let mut rest = name;
    let mut modifiers = 0;
    loop {
        if let Some(next) = rest.strip_prefix("opt-") {
            modifiers |= 1;
            rest = next;
        } else if let Some(next) = rest.strip_prefix("ctrl-") {
            modifiers |= 2;
            rest = next;
        } else if let Some(next) = rest.strip_prefix("cmd-") {
            modifiers |= 4;
            rest = next;
        } else {
            break;
        }
    }
    let code = match rest {
        "enter" => 36,
        "escape" => 53,
        "space" => 49,
        "delete" => 51,
        "a" => 0,
        "s" => 1,
        "d" => 2,
        "f" => 3,
        "h" => 4,
        "g" => 5,
        "z" => 6,
        "x" => 7,
        "c" => 8,
        "v" => 9,
        "b" => 11,
        "q" => 12,
        "w" => 13,
        "e" => 14,
        "r" => 15,
        "y" => 16,
        "t" => 17,
        "o" => 31,
        "u" => 32,
        "i" => 34,
        "p" => 35,
        "l" => 37,
        "j" => 38,
        "k" => 40,
        "n" => 45,
        "m" => 46,
        _ => return None,
    };
    Some((code, modifiers))
}

fn read_mac_ime(s: &str) -> Vec<(f32, MacIme)> {
    s.split(';')
        .filter_map(|one| {
            let (at, what) = one.trim().split_once('=')?;
            let at = at.trim().parse().ok()?;
            if let Some(text) = what.strip_prefix("mark:") {
                Some((at, MacIme::Mark(text.to_string())))
            } else if let Some(text) = what.strip_prefix("commit:") {
                Some((at, MacIme::Commit(text.to_string())))
            } else if let Some(key) = what.strip_prefix("key:").and_then(mac_key) {
                let (code, modifiers) = key;
                Some((at, MacIme::Key { code, modifiers }))
            } else {
                (what == "cancel").then_some((at, MacIme::Cancel))
            }
        })
        .collect()
}

/// "1=Q+;2=Q-;3=Space;4='canon'"
fn read_typing(text: &str) -> Vec<(f32, Typing)> {
    let mut out = Vec::new();
    for (time, what) in text.split(';').filter_map(|part| part.split_once('=')) {
        let Ok(time) = time.trim().parse() else { continue };
        if let Some(words) = what.strip_prefix('\'').and_then(|w| w.strip_suffix('\'')) {
            out.push((time, Typing::Text(words.into())));
            continue;
        }
        let key = match what.trim_end_matches(['+', '-']) {
            "Cmd" => KeyCode::LeftSuper,
            "Shift" => KeyCode::LeftShift,
            "Alt" => KeyCode::LeftAlt,
            name => match keys::called(name) {
                Some(key) => key,
                None => continue,
            },
        };
        if !what.ends_with('-') {
            out.push((time, Typing::Down(key)));
        }
        if !what.ends_with('+') {
            out.push((time, Typing::Up(key)));
        }
    }
    out
}

/// "1=700,400+;2=700,400~-300"
fn read_mouse(text: &str) -> Vec<(f32, Vec2, Mouse)> {
    let read = |part: &str| {
        let (time, rest) = part.trim().split_once('=')?;
        let (x, rest) = rest.split_once(',')?;
        let (y, what) = if let Some((y, by)) = rest.split_once('~') {
            (y, Mouse::Wheel(by.parse().ok()?))
        } else if let Some(y) = rest.strip_suffix('+') {
            (y, Mouse::Down)
        } else if let Some(y) = rest.strip_suffix('-') {
            (y, Mouse::Up)
        } else {
            (rest, Mouse::Move)
        };
        Some((time.parse().ok()?, vec2(x.parse().ok()?, y.parse().ok()?), what))
    };
    text.split(';').filter_map(read).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_are_read() {
        let key = |pitch, on| Input::Key(InputNote { pitch, vel: if on { 92 } else { 0 }, on });
        assert_eq!(read_keys("2=60-P-, 1=60+P+"), [(1.0, key(60, true)), (1.0, Input::Pedal(127)), (2.0, key(60, false)), (2.0, Input::Pedal(0))]);
        let typing = read_typing("1=Q+;2=Space;3='ab'");
        let space = [Typing::Down(KeyCode::Space), Typing::Up(KeyCode::Space)];
        assert_eq!(typing, [(1.0, Typing::Down(KeyCode::Q)), (2.0, space[0].clone()), (2.0, space[1].clone()), (3.0, Typing::Text("ab".into()))]);
        assert_eq!(read_bytes("1=90 3c 64, 2.5=b0 40 7F,x"), [(1.0, vec![0x90, 0x3c, 0x64]), (2.5, vec![0xb0, 0x40, 0x7f])]);
        let mouse = read_mouse("1=7,4;1.5=7,4+;2=7,4-;3=7,4~-30");
        let at = vec2(7.0, 4.0);
        assert_eq!(mouse, [(1.0, at, Mouse::Move), (1.5, at, Mouse::Down), (2.0, at, Mouse::Up), (3.0, at, Mouse::Wheel(-30.0))]);
    }
}
