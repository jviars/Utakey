//! The piece library: what you play, how far you got, and when you practised.
//!
//! Persisted as JSON beside the settings. Dates are kept as unix seconds and
//! rendered as friendly words — "today", "yesterday", a weekday — because
//! that is how people remember playing.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::extension::config_dir;

/// one judged pass through the piece, kept small: how it went, not why
#[derive(Clone, Serialize, Deserialize)]
pub struct Attempt {
    pub date: f64,
    /// "melody", "rhythm" or "recital"
    pub mode: String,
    /// 0..1 share of your notes struck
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
}

impl PieceEntry {
    pub fn started(&self) -> bool {
        self.furthest_second > 4.0
    }

    pub fn finished(&self) -> bool {
        self.duration > 0.0 && self.furthest_second >= self.duration - 6.0
    }

    pub fn seconds_left(&self) -> f32 {
        (self.duration - self.furthest_second).max(0.0)
    }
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
        let path = config_dir().join("library.json");
        let mut lib: Library = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        lib.ensure_bundled();
        lib
    }

    pub fn save(&self) {
        let path = config_dir().join("library.json");
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }

    /// the Canon ships with the app and always has a place in the library
    fn ensure_bundled(&mut self) {
        if self.pieces.iter().any(|p| p.id == "bundled.canon") {
            return;
        }
        self.pieces.insert(
            0,
            PieceEntry {
                id: "bundled.canon".into(),
                path: None,
                title: "Canon in D".into(),
                subtitle: "Johann Pachelbel".into(),
                duration: 0.0,
                total_bars: 0,
                furthest_second: 0.0,
                furthest_bar: 0,
                last_played: None,
                added_at: 0.0,
                attempts: Vec::new(),
                loop_region: None,
                bookmarks: Vec::new(),
            },
        );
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

    /// add a midi file, or return the existing entry for the same bytes.
    /// the file is copied into the library folder so moving the original
    /// does not break anything
    pub fn add_file(&mut self, source: &std::path::Path, data: &[u8], title: String, duration: f32, total_bars: usize, now: f64) -> String {
        let id = format!("file.{:016x}", fnv(data));
        if self.pieces.iter().any(|p| p.id == id) {
            return id;
        }
        let dir = config_dir().join("pieces");
        let _ = std::fs::create_dir_all(&dir);
        let dest = dir.join(format!("{}.mid", &id[5..]));
        let _ = std::fs::write(&dest, data);
        let _ = source; // the copy is what matters from here on
        self.pieces.push(PieceEntry {
            id: id.clone(),
            path: Some(dest),
            title,
            subtitle: "Your music".into(),
            duration,
            total_bars,
            furthest_second: 0.0,
            furthest_bar: 0,
            last_played: None,
            added_at: now,
            attempts: Vec::new(),
            loop_region: None,
            bookmarks: Vec::new(),
        });
        id
    }

    /// the furthest position only ever moves forward
    pub fn record_progress(&mut self, id: &str, second: f32, bar: usize) {
        if let Some(p) = self.piece_mut(id) {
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

    pub fn record_practice(&mut self, seconds: f32, now: f64) {
        if seconds <= 0.0 {
            return;
        }
        *self.practice.entry(day_key(now)).or_insert(0.0) += seconds;
    }

    /// minutes practised on each day of the current week, monday first
    pub fn week_minutes(&self, now: f64) -> [f32; 7] {
        let mut out = [0.0f32; 7];
        let today = days_since_epoch(now);
        let dow = weekday(today); // 0 = monday
        let monday = today - dow as i64;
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

    /// minutes practised in the week before this one
    pub fn last_week_total_minutes(&self, now: f64) -> f32 {
        let today = days_since_epoch(now);
        let monday = today - weekday(today) as i64;
        let mut total = 0.0;
        for i in 0..7i64 {
            let key = day_key_from_days(monday - 7 + i);
            if let Some(s) = self.practice.get(&key) {
                total += s / 60.0;
            }
        }
        total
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

pub fn days_since_epoch(unix: f64) -> i64 {
    (unix / 86400.0).floor() as i64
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
        None => return "Not yet".into(),
    };
    let diff = days_since_epoch(now) - days_since_epoch(ts);
    match diff {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => {
            let names = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
            names[weekday(days_since_epoch(ts)) as usize].to_string()
        }
        7..=13 => "Last week".into(),
        14..=29 => format!("{} weeks ago", diff / 7),
        30..=364 => format!("{} months ago", diff / 30),
        _ => "Long ago".into(),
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
        format!("{} min", total)
    } else {
        let h = total / 60;
        let m = total % 60;
        if m == 0 {
            format!("{} h", h)
        } else {
            format!("{} h {} min", h, m)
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
        // 1970-01-01, thursday
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(weekday(0), 3);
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
        lib.record_practice(1800.0, monday_noon);
        // friday of the same week
        lib.record_practice(600.0, monday_noon + 4.0 * 86400.0);
        let week = lib.week_minutes(monday_noon + 4.0 * 86400.0);
        assert_eq!(week[0], 30.0);
        assert_eq!(week[4], 10.0);
        assert_eq!(lib.week_total_minutes(monday_noon + 4.0 * 86400.0), 40.0);
        // the week before is empty; the week after, this becomes last week
        assert_eq!(lib.last_week_total_minutes(monday_noon), 0.0);
        assert_eq!(lib.last_week_total_minutes(monday_noon + 7.0 * 86400.0), 40.0);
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
        assert_eq!(p.loop_region, Some((12.0, 30.0)));
        assert_eq!(p.bookmarks, vec![8.0, 42.0]);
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
