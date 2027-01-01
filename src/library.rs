//! The piece library: what you play, how far you got, and when you practised.
//!
//! Persisted as JSON beside the settings. Dates are kept as unix seconds and
//! rendered as friendly words — "today", "yesterday", a weekday — because
//! that is how people remember playing.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::i18n::say;
use crate::extension::{config_dir, follow};
use crate::store;

/// one judged pass through the piece, kept small: how it went, not why
#[derive(Clone, Serialize, Deserialize)]
pub struct Attempt {
    pub date: f64,
    /// "melody", "rhythm" or "recital"
    pub mode: String,
    /// 0..1 share of what you played that was right
    pub accuracy: f32,
    pub grade: String,
    /// average absolute timing error in milliseconds, when the mode judges time
    pub timing_ms: f32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PieceEntry {
    /// stable identity: "bundled.canon" or "file.<hash>"
    pub id: String,
    /// where the midi bytes live; None for the bundled piece
    pub path: Option<PathBuf>,
    pub title: String,
    pub subtitle: String,
    pub duration: f32,
    pub total_bars: usize,
    /// the furthest the music has ever reached, in seconds and bars
    pub furthest_second: f32,
    pub furthest_bar: usize,
    /// where you last stopped, in seconds. Files saved before this was kept
    /// fall back to the furthest point
    #[serde(default)]
    pub stopped_second: Option<f32>,
    #[serde(default)]
    pub stopped_bar: usize,
    pub last_played: Option<f64>,
    pub added_at: f64,
    /// judged passes, newest last — trimmed to the most recent few dozen
    #[serde(default)]
    pub attempts: Vec<Attempt>,
    /// loop start and end in seconds, when one is set
    #[serde(default)]
    pub loop_region: Option<(f32, f32)>,
    /// moments worth jumping back to, in seconds
    #[serde(default)]
    pub bookmarks: Vec<f32>,
    /// practice seconds per day, keyed "YYYY-MM-DD"
    #[serde(default)]
    pub practice: BTreeMap<String, f32>,
    /// the bars that went wrong the last time you played them, counted from 0,
    /// and how many mistakes there were
    #[serde(default)]
    pub trouble: BTreeMap<usize, u32>,
    /// how many half steps higher than written it is played
    #[serde(default)]
    pub transpose: i8,
    /// one of those you like best
    #[serde(default)]
    pub favourite: bool,
    /// how hard it is, from 1 to 5; see `level.rs`
    #[serde(default)]
    pub level: Option<f32>,
    /// how often you played it from the first note to the last, and graded
    #[serde(default)]
    pub finishes: u32,
    /// the fastest that went with hardly a mistake, 1 for full speed
    #[serde(default)]
    pub fastest: Option<f32>,
    /// the most notes right in a row
    #[serde(default)]
    pub longest_run: u32,
}

/// how many seconds make a day one on which you practised
const A_DAY: f32 = 60.0;

/// a piece that has been taken out, until it is certain that it stays out
pub struct Removed {
    pub entry: PieceEntry,
    at: usize,
    was_current: bool,
}

impl PieceEntry {
    fn new(id: &str, path: Option<PathBuf>, title: String, subtitle: &str, now: f64) -> Self {
        PieceEntry {
            id: id.into(),
            path,
            title,
            subtitle: subtitle.into(),
            duration: 0.0,
            total_bars: 0,
            furthest_second: 0.0,
            furthest_bar: 0,
            stopped_second: None,
            stopped_bar: 0,
            last_played: None,
            added_at: now,
            attempts: Vec::new(),
            loop_region: None,
            bookmarks: Vec::new(),
            practice: BTreeMap::new(),
            trouble: BTreeMap::new(),
            transpose: 0,
            favourite: false,
            level: None,
            finishes: 0,
            fastest: None,
            longest_run: 0,
        }
    }

    /// what people read in lists and on the player. The stored name stays the
    /// stable English one; only names that ship with the app or are written by
    /// the exercise maker have translations.
    pub fn display_title(&self) -> String {
        crate::exercises::generated_title(&self.title).unwrap_or_else(|| crate::registry::piece_name(&self.title).to_string())
    }

    /// the composer or attribution, likewise
    pub fn display_subtitle(&self) -> &str {
        crate::registry::piece_name(&self.subtitle)
    }

    pub fn started(&self) -> bool {
        self.furthest_second > 4.0
    }

    pub fn finished(&self) -> bool {
        self.duration > 0.0 && self.furthest_second >= self.duration - 6.0
    }

    /// where "Continue" picks up, in seconds and bars: where you stopped, or
    /// the beginning if that was the end
    pub fn resume(&self) -> (f32, usize) {
        let (second, bar) = match self.stopped_second {
            Some(second) => (second, self.stopped_bar),
            None => (self.furthest_second, self.furthest_bar),
        };
        if second >= self.duration - 6.0 { (0.0, 0) } else { (second.max(0.0), bar) }
    }

    /// the pass with the most right; of two the same, the later one
    pub fn best(&self) -> Option<&Attempt> {
        self.attempts.iter().max_by(|a, b| a.accuracy.total_cmp(&b.accuracy))
    }

    /// how long you have practised it, in minutes, and on how many days
    pub fn practised(&self) -> (f32, usize) {
        (self.practice.values().sum::<f32>() / 60.0, self.practice.len())
    }
}

/// how adding a piece can fail. Readers return machine-shaped problems so the
/// caller can make one whole sentence of them.
#[derive(Debug)]
pub enum AddFileError {
    Copy(std::io::Error),
}

#[derive(Serialize, Deserialize)]
pub struct Library {
    pub pieces: Vec<PieceEntry>,
    /// practice seconds per day, keyed "YYYY-MM-DD"
    pub practice: HashMap<String, f32>,
    /// piece most recently opened — the hero card continues it
    #[serde(default)]
    pub current_id: String,
}

impl Default for Library {
    fn default() -> Self {
        Library { pieces: Vec::new(), practice: HashMap::new(), current_id: "bundled.canon".into() }
    }
}

impl Library {
    pub fn load() -> Self {
        let mut lib: Library = store::load(&config_dir().join("library.json"));
        let kept = config_dir().join("pieces");
        lib.pieces.iter_mut().filter_map(|p| p.path.as_mut()).for_each(|path| follow(path, &kept));
        lib.ensure_bundled();
        lib
    }

    pub fn save(&self) {
        store::save(&config_dir().join("library.json"), self);
    }

    /// the Canon ships with the app and always has a place in the library
    fn ensure_bundled(&mut self) {
        if self.pieces.iter().any(|p| p.id == "bundled.canon") {
            return;
        }
        self.pieces.insert(0, PieceEntry::new("bundled.canon", None, "Canon in D".into(), "Johann Pachelbel", 0.0));
    }

    pub fn piece(&self, id: &str) -> Option<&PieceEntry> {
        self.pieces.iter().find(|p| p.id == id)
    }

    pub fn piece_mut(&mut self, id: &str) -> Option<&mut PieceEntry> {
        self.pieces.iter_mut().find(|p| p.id == id)
    }

    /// fill in the measured facts of a piece once its score is known
    pub fn measure(&mut self, id: &str, duration: f32, total_bars: usize) {
        if let Some(p) = self.piece_mut(id) {
            p.duration = duration;
            p.total_bars = total_bars;
        }
    }

    /// add a piece, or return the existing entry for the same bytes.
    /// the file is copied into the library folder so moving the original
    /// does not break anything
    pub fn add_file(&mut self, data: &[u8], title: String, duration: f32, total_bars: usize, now: f64) -> Result<String, AddFileError> {
        let id = id_of(data);
        let dir = config_dir().join("pieces");
        let dest = dir.join(format!("{}.{}", &id[5..], ending(data)));
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&dest, data))
            .map_err(AddFileError::Copy)?;
        // adding a piece again also repairs its copy, should that have gone missing
        if self.pieces.iter().any(|p| p.id == id) {
            return Ok(id);
        }
        self.pieces.push(PieceEntry { duration, total_bars, ..PieceEntry::new(&id, Some(dest), title, "Your music", now) });
        Ok(id)
    }

    /// a blank title is no title; a blank composer is fine
    pub fn rename(&mut self, id: &str, title: Option<&str>, composer: Option<&str>) {
        let tidy = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect::<String>();
        if let Some(p) = self.piece_mut(id) {
            // a shipped name left as it reads keeps following the language
            if let Some(title) = title.map(tidy).filter(|t| !t.is_empty() && *t != p.display_title()) {
                p.title = title;
            }
            if let Some(composer) = composer.map(tidy).filter(|c| c != p.display_subtitle()) {
                p.subtitle = composer;
            }
        }
    }

    /// your pieces, first what you last played or have just added
    pub fn recent(&self) -> Vec<&PieceEntry> {
        let when = |p: &PieceEntry| p.last_played.unwrap_or(p.added_at);
        let mut pieces: Vec<&PieceEntry> = self.pieces.iter().collect();
        pieces.sort_by(|a, b| when(b).total_cmp(&when(a)));
        pieces
    }

    /// Take a piece out. Its file stays until `delete_file`, in case you want
    /// it back. The one that ships with the app can't be taken out.
    pub fn take_out(&mut self, id: &str) -> Result<Removed, String> {
        let at = self.pieces.iter().position(|p| p.id == id).ok_or(say("That piece isn't in the library"))?;
        if self.pieces[at].path.is_none() {
            return Err(crate::say!("“{title}” comes with the app and stays", title = self.pieces[at].display_title()));
        }
        let entry = self.pieces.remove(at);
        let was_current = self.current_id == id;
        if was_current {
            let last = self.pieces.iter().max_by(|a, b| a.last_played.unwrap_or(0.0).total_cmp(&b.last_played.unwrap_or(0.0)));
            self.current_id = last.map(|p| p.id.clone()).unwrap_or_default();
        }
        Ok(Removed { entry, at, was_current })
    }

    /// back where it was, with everything it had
    pub fn put_back(&mut self, removed: Removed) {
        let Removed { entry, at, was_current } = removed;
        // added again in the meantime: the old one knows more about you
        self.pieces.retain(|p| p.id != entry.id);
        if was_current {
            self.current_id = entry.id.clone();
        }
        self.pieces.insert(at.min(self.pieces.len()), entry);
    }

    /// Delete the library's copy of the file of a piece that is gone for good,
    /// unless it has been added again.
    pub fn delete_file(&self, entry: &PieceEntry) {
        let Some(path) = entry.path.as_ref().filter(|_| self.piece(&entry.id).is_none()) else { return };
        // only ever the copy made by `add_file`
        if path.parent() == Some(config_dir().join("pieces").as_path()) {
            if let Err(e) = std::fs::remove_file(path) {
                eprintln!("could not delete {}: {e}", path.display());
            }
        }
    }

    /// A bar was played, with this many mistakes. One that is whole again is no
    /// longer a trouble.
    pub fn record_bar(&mut self, id: &str, bar: usize, mistakes: u32) {
        if let Some(p) = self.piece_mut(id) {
            if mistakes > 0 {
                p.trouble.insert(bar, mistakes);
            } else {
                p.trouble.remove(&bar);
            }
        }
    }

    /// where you are now; the furthest position only ever moves forward
    pub fn record_progress(&mut self, id: &str, second: f32, bar: usize) {
        if let Some(p) = self.piece_mut(id) {
            p.stopped_second = Some(second);
            p.stopped_bar = bar;
            if second > p.furthest_second {
                p.furthest_second = second;
                p.furthest_bar = p.furthest_bar.max(bar);
            }
        }
    }

    pub fn touch_played(&mut self, id: &str, now: f64) {
        if let Some(p) = self.piece_mut(id) {
            p.last_played = Some(now);
        }
        self.current_id = id.to_string();
    }

    /// a judged pass joins the piece's history; the tail is trimmed
    pub fn record_attempt(&mut self, id: &str, attempt: Attempt) {
        if let Some(p) = self.piece_mut(id) {
            p.attempts.push(attempt);
            if p.attempts.len() > 40 {
                let drop = p.attempts.len() - 40;
                p.attempts.drain(..drop);
            }
        }
    }

    /// What a judged pass adds to all the others. Only one that was `whole`
    /// counts as having played the piece. `kept` is the speed it kept up with
    /// hardly a mistake, if it did
    pub fn record_pass(&mut self, id: &str, run: u32, whole: bool, kept: Option<f32>) {
        if let Some(p) = self.piece_mut(id) {
            p.longest_run = p.longest_run.max(run);
            p.finishes += whole as u32;
            if let Some(speed) = kept.filter(|_| whole) {
                p.fastest = Some(p.fastest.unwrap_or(0.0).max(speed));
            }
        }
    }

    pub fn set_level(&mut self, id: &str, level: f32) {
        if let Some(p) = self.piece_mut(id) {
            p.level = Some(level);
        }
    }

    /// one of those you like best, or no longer
    pub fn toggle_favourite(&mut self, id: &str) {
        if let Some(p) = self.piece_mut(id) {
            p.favourite ^= true;
        }
    }

    pub fn set_loop(&mut self, id: &str, region: Option<(f32, f32)>) {
        if let Some(p) = self.piece_mut(id) {
            p.loop_region = region;
        }
    }

    pub fn add_bookmark(&mut self, id: &str, at: f32) {
        if let Some(p) = self.piece_mut(id) {
            if !p.bookmarks.iter().any(|b| (b - at).abs() < 0.5) {
                p.bookmarks.push(at);
                p.bookmarks.sort_by(|a, b| a.partial_cmp(b).unwrap());
            }
        }
    }

    pub fn remove_bookmark(&mut self, id: &str, at: f32) {
        if let Some(p) = self.piece_mut(id) {
            p.bookmarks.retain(|b| (b - at).abs() >= 0.5);
        }
    }

    pub fn record_practice(&mut self, id: &str, seconds: f32, now: f64) {
        if seconds <= 0.0 {
            return;
        }
        *self.practice.entry(day_key(now)).or_insert(0.0) += seconds;
        if let Some(p) = self.piece_mut(id) {
            *p.practice.entry(day_key(now)).or_insert(0.0) += seconds;
        }
    }

    /// seconds practised today
    pub fn today(&self, now: f64) -> f32 {
        self.practice.get(&day_key(now)).copied().unwrap_or(0.0)
    }

    /// how many days in a row you have practised, up to today. Today isn't
    /// over yet, so it breaks nothing by being empty
    pub fn days_in_a_row(&self, now: f64) -> usize {
        let today = days_since_epoch(now);
        let practised = |back: i64| self.practice.get(&day_key_from_days(today - back)).is_some_and(|s| *s >= A_DAY);
        let from = !practised(0) as i64;
        (from..).take_while(|back| practised(*back)).count()
    }

    /// minutes practised on each day of the current week, monday first
    pub fn week_minutes(&self, now: f64) -> [f32; 7] {
        let mut out = [0.0f32; 7];
        let today = days_since_epoch(now);
        let dow = weekday(today); // 0 = monday
        let monday = today - dow;
        for i in 0..7i64 {
            let key = day_key_from_days(monday + i);
            if let Some(s) = self.practice.get(&key) {
                out[i as usize] = s / 60.0;
            }
        }
        out
    }

    pub fn week_total_minutes(&self, now: f64) -> f32 {
        self.week_minutes(now).iter().sum()
    }
}

/// what a piece is known by: the same bytes are the same piece
pub fn id_of(data: &[u8]) -> String {
    format!("file.{:016x}", fnv(data))
}

/// what a file of music with these bytes should be called
fn ending(data: &[u8]) -> &'static str {
    match data {
        [b'M', b'T', b'h', b'd', ..] => "mid",
        [b'P', b'K', ..] => "mxl",
        [b'R', b'I', b'F', b'F', ..] => "mid",
        _ => "musicxml",
    }
}

fn fnv(data: &[u8]) -> u64 {
    let mut h = 1469598103934665603u64;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

// ---- civil calendar arithmetic, no dependencies ----

/// a moment as the clocks where you are show it
fn local(unix: f64) -> Option<libc::tm> {
    let time = unix as libc::time_t;
    // SAFETY: both pointers are to live locals, and an all-zero `tm` is valid
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        #[cfg(unix)]
        let ok = !libc::localtime_r(&time, &mut tm).is_null();
        #[cfg(windows)]
        let ok = libc::localtime_s(&mut tm, &time) == 0;
        ok.then_some(tm)
    }
}

/// the calendar day where you are: practice at nine in the evening belongs to
/// today, whatever the date already is in Greenwich
pub fn days_since_epoch(unix: f64) -> i64 {
    match local(unix) {
        Some(tm) => days_from_civil(tm.tm_year as i64 + 1900, tm.tm_mon as i64 + 1, tm.tm_mday as i64),
        None => (unix / 86400.0).floor() as i64,
    }
}

/// the time of day, "14:05"
pub fn fmt_clock(unix: f64) -> String {
    local(unix).map_or(String::new(), |tm| format!("{}:{:02}", tm.tm_hour, tm.tm_min))
}

/// the inverse of `civil_from_days`
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

/// 0 = monday … 6 = sunday. 1970-01-01 was a thursday.
pub fn weekday(days: i64) -> i64 {
    (days + 3).rem_euclid(7)
}

/// days back to (year, month, day) — the civil calendar conversion from
/// Howard Hinnant's chrono paper, compact and branchless
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn day_key(unix: f64) -> String {
    day_key_from_days(days_since_epoch(unix))
}

pub fn day_key_from_days(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// how long ago a piece was played, in the words of the design
pub fn describe_last_played(ts: Option<f64>, now: f64) -> String {
    let ts = match ts {
        Some(t) => t,
        None => return say("Not yet").into(),
    };
    let diff = days_since_epoch(now) - days_since_epoch(ts);
    match diff {
        0 => say("Today").into(),
        1 => say("Yesterday").into(),
        2..=6 => {
            let names = [say("Monday"), say("Tuesday"), say("Wednesday"), say("Thursday"), say("Friday"), say("Saturday"), say("Sunday")];
            names[weekday(days_since_epoch(ts)) as usize].to_string()
        }
        7..=13 => say("Last week").into(),
        14..=29 => crate::say!("{n} weeks ago", n = diff / 7),
        30..=364 => crate::say!("{n} months ago", n = diff / 30),
        _ => say("Long ago").into(),
    }
}

pub fn fmt_duration(secs: f32) -> String {
    let t = secs.max(0.0) as u32;
    format!("{}:{:02}", t / 60, t % 60)
}

/// "2 h 18 min" for the practice headline
pub fn fmt_hours_minutes(minutes: f32) -> String {
    let total = minutes.round() as u32;
    if total < 60 {
        crate::say!("{n} min", n = total)
    } else {
        let h = total / 60;
        let m = total % 60;
        if m == 0 {
            crate::say!("{n} h", n = h)
        } else {
            crate::say!("{h} h {m} min", h = h, m = m)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_calendar_round_trips() {
        // 2024-01-15 was a monday, fourteen days into the year
        assert_eq!(civil_from_days(19737), (2024, 1, 15));
        assert_eq!(weekday(19737), 0);
        // new year's day 2024 was a monday too
        assert_eq!(civil_from_days(19723), (2024, 1, 1));
        assert_eq!(weekday(19723), 0);
        for day in [-1000, 0, 58, 59, 60, 19723, 19782, 20816] {
            let (y, m, d) = civil_from_days(day);
            assert_eq!(days_from_civil(y, m as i64, d as i64), day);
        }
        // 1970-01-01, thursday
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(weekday(0), 3);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn days_follow_the_local_clock() {
        // just before and after midnight in Greenwich; the system's own `date`
        // says which day that is here
        for unix in [19737 * 86400 - 1800, 19737 * 86400 + 1800, 19900 * 86400 - 60] {
            let out = std::process::Command::new("date").args(["-r", &unix.to_string(), "+%Y-%m-%d"]).output().unwrap();
            assert_eq!(day_key(unix as f64), String::from_utf8_lossy(&out.stdout).trim());
        }
    }

    #[test]
    fn recent_is_what_you_played_or_added_last() {
        let mut lib = Library::default();
        lib.ensure_bundled();
        let canon = lib.pieces.remove(0);
        for (id, played, added) in [("old", None, 10.0), ("played", Some(300.0), 20.0), ("new", None, 200.0), ("long ago", Some(100.0), 5.0)] {
            lib.pieces.push(PieceEntry { id: id.into(), last_played: played, added_at: added, ..canon.clone() });
        }
        assert_eq!(lib.recent().iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["played", "new", "long ago", "old"]);
    }

    #[test]
    fn continue_picks_up_where_you_stopped() {
        let mut lib = Library::default();
        lib.ensure_bundled();
        lib.measure("bundled.canon", 200.0, 50);
        lib.record_progress("bundled.canon", 150.0, 37);
        lib.record_progress("bundled.canon", 20.0, 5);
        assert_eq!(lib.piece("bundled.canon").unwrap().resume(), (20.0, 5));
        lib.record_progress("bundled.canon", 199.0, 49);
        assert_eq!(lib.piece("bundled.canon").unwrap().resume(), (0.0, 0));
        // a library saved by an earlier version has no such field
        let old: PieceEntry = serde_json::from_str(
            r#"{"id":"a","path":null,"title":"","subtitle":"","duration":200.0,"total_bars":50,
                "furthest_second":90.0,"furthest_bar":22,"last_played":null,"added_at":0.0}"#,
        )
        .unwrap();
        assert_eq!(old.resume(), (90.0, 22));
    }

    #[test]
    fn days_in_a_row_forgive_a_day_that_has_only_begun() {
        let noon = 19737.0 * 86400.0 + 43200.0;
        let mut lib = Library::default();
        assert_eq!(lib.days_in_a_row(noon), 0);
        for back in 1..=3 {
            lib.practice.insert(day_key(noon - back as f64 * 86400.0), 300.0);
        }
        // nothing yet today, then a few seconds, then enough
        assert_eq!(lib.days_in_a_row(noon), 3);
        lib.practice.insert(day_key(noon), 5.0);
        assert_eq!(lib.days_in_a_row(noon), 3);
        lib.practice.insert(day_key(noon), 90.0);
        assert_eq!(lib.days_in_a_row(noon), 4);
        lib.practice.remove(&day_key(noon - 86400.0));
        assert_eq!(lib.days_in_a_row(noon), 1);
    }

    #[test]
    fn only_a_whole_pass_without_mistakes_sets_a_speed() {
        let mut lib = Library::default();
        lib.pieces.push(PieceEntry::new("a", None, "A".into(), "", 0.0));
        lib.record_pass("a", 12, false, Some(1.2));
        assert_eq!((lib.pieces[0].finishes, lib.pieces[0].fastest, lib.pieces[0].longest_run), (0, None, 12));
        lib.record_pass("a", 40, true, Some(0.8));
        lib.record_pass("a", 9, true, None);
        lib.record_pass("a", 9, true, Some(0.7));
        assert_eq!((lib.pieces[0].finishes, lib.pieces[0].fastest, lib.pieces[0].longest_run), (3, Some(0.8), 40));
    }

    #[test]
    fn last_played_words() {
        let noon_today = 19737.0 * 86400.0 + 43200.0;
        assert_eq!(describe_last_played(None, noon_today), "Not yet");
        assert_eq!(describe_last_played(Some(noon_today), noon_today), "Today");
        assert_eq!(describe_last_played(Some(noon_today - 86400.0), noon_today), "Yesterday");
        // friday the 12th, three days before monday the 15th
        let friday = noon_today - 3.0 * 86400.0;
        assert_eq!(describe_last_played(Some(friday), noon_today), "Friday");
        let long = noon_today - 9.0 * 86400.0;
        assert_eq!(describe_last_played(Some(long), noon_today), "Last week");
    }

    #[test]
    fn week_buckets_align_to_monday() {
        let mut lib = Library::default();
        // monday 2024-01-15, noon
        let monday_noon = 19737.0 * 86400.0 + 43200.0;
        lib.record_practice("", 1800.0, monday_noon);
        // friday of the same week
        lib.record_practice("", 600.0, monday_noon + 4.0 * 86400.0);
        let week = lib.week_minutes(monday_noon + 4.0 * 86400.0);
        assert_eq!(week[0], 30.0);
        assert_eq!(week[4], 10.0);
        assert_eq!(lib.week_total_minutes(monday_noon + 4.0 * 86400.0), 40.0);
        // a new week starts from nothing
        assert_eq!(lib.week_total_minutes(monday_noon + 7.0 * 86400.0), 0.0);
    }

    #[test]
    fn a_piece_knows_how_long_it_was_practised() {
        let mut lib = Library::default();
        lib.ensure_bundled();
        let noon = 19737.0 * 86400.0 + 43200.0;
        assert_eq!(lib.piece("bundled.canon").unwrap().practised(), (0.0, 0));
        for (seconds, day) in [(60.0, 0.0), (120.0, 0.0), (180.0, 2.0)] {
            lib.record_practice("bundled.canon", seconds, noon + day * 86400.0);
        }
        assert_eq!(lib.piece("bundled.canon").unwrap().practised(), (6.0, 2));
    }

    #[test]
    fn attempts_bookmarks_and_loops_stick() {
        let mut lib = Library::default();
        lib.ensure_bundled();
        lib.record_attempt(
            "bundled.canon",
            Attempt { date: 1.0, mode: "melody".into(), accuracy: 0.9, grade: "A".into(), timing_ms: 0.0 },
        );
        lib.set_loop("bundled.canon", Some((12.0, 30.0)));
        lib.add_bookmark("bundled.canon", 42.0);
        lib.add_bookmark("bundled.canon", 42.1); // too close — same moment
        lib.add_bookmark("bundled.canon", 8.0);
        let p = lib.piece("bundled.canon").unwrap();
        assert_eq!(p.attempts.len(), 1);
        assert_eq!(p.best().map(|a| a.grade.as_str()), Some("A"));
        assert_eq!(p.loop_region, Some((12.0, 30.0)));
        assert_eq!(p.bookmarks, vec![8.0, 42.0]);
    }

    #[test]
    fn a_removed_piece_comes_back_whole() {
        let mut lib = Library::default();
        lib.ensure_bundled();
        let now = 1000.0;
        let a = lib.add_file(b"MThd first", "First".into(), 10.0, 4, now).unwrap();
        let b = lib.add_file(b"MThd second", "Second".into(), 10.0, 4, now).unwrap();
        lib.touch_played(&a, now);
        lib.add_bookmark(&a, 3.0);
        lib.record_bar(&a, 2, 5);
        let file = lib.piece(&a).unwrap().path.clone().unwrap();
        assert!(file.extension().is_some_and(|e| e == "mid"));

        let removed = lib.take_out(&a).unwrap();
        assert!(lib.piece(&a).is_none() && lib.current_id != a && file.exists());
        lib.put_back(removed);
        assert_eq!((lib.pieces[1].id.as_str(), lib.current_id.as_str()), (a.as_str(), a.as_str()));
        assert_eq!((lib.pieces[1].bookmarks.as_slice(), lib.pieces[1].trouble[&2]), ([3.0].as_slice(), 5));

        // for good, unless it was added again before the file went
        let removed = lib.take_out(&a).unwrap();
        lib.add_file(b"MThd first", "First".into(), 10.0, 4, now).unwrap();
        lib.delete_file(&removed.entry);
        assert!(file.exists());
        let removed = lib.take_out(&a).unwrap();
        lib.delete_file(&removed.entry);
        assert!(!file.exists() && lib.piece(&b).is_some());
        assert!(lib.take_out("bundled.canon").is_err());
    }

    #[test]
    fn progress_only_moves_forward() {
        let mut lib = Library::default();
        lib.ensure_bundled();
        lib.record_progress("bundled.canon", 100.0, 12);
        lib.record_progress("bundled.canon", 40.0, 4);
        let p = lib.piece("bundled.canon").unwrap();
        assert_eq!(p.furthest_second, 100.0);
        assert_eq!(p.furthest_bar, 12);
    }
}
