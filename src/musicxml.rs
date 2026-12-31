//! Notation files: MusicXML, as MuseScore, Sibelius, Finale and Dorico write
//! it, plain (`.musicxml`, `.xml`) or packed (`.mxl`). They become the same
//! `Score` as a MIDI file does, and know more: which hand plays what, and with
//! which finger.
//!
//! What is written to be played again is played again: repeats, first and
//! second endings, da capo and dal segno. A song with a piano part opens with
//! that part only.

use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};

use crate::midi::{one_key_at_a_time, tick_seconds, Hand, Note, Score};
use crate::pedal::steps;
use crate::utaext;

/// Positions are counted in parts of a quarter note this small, so that every
/// way of dividing one that programs use comes out whole.
const QUARTER: i64 = 5040 * 1024;
/// ticks to a quarter note in the finished score
const DIVISION: i64 = 480;
/// the largest a packed file may turn out to be
const LARGEST: u64 = 64 * 1024 * 1024;
/// how deep one thing may lie in another
const DEEPEST: usize = 64;
/// bars, once everything has been repeated
const MOST_BARS: usize = 5000;
/// no bar is longer than this, nor is a note
const LONGEST: i64 = QUARTER * 1024;

/// is it one of these files, going by what is in it?
pub fn is_musicxml(data: &[u8]) -> bool {
    if data.starts_with(b"PK\x03\x04") {
        return true;
    }
    let start = &data[..data.len().min(4)];
    // with or without a mark of its encoding in front
    let start = start.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(start);
    start.starts_with(&[0xFF, 0xFE]) || start.starts_with(&[0xFE, 0xFF]) || data.iter().find(|b| !b.is_ascii_whitespace() && ![0xEF, 0xBB, 0xBF].contains(*b)) == Some(&b'<')
}

/// what the piece calls itself, and who wrote it, where the file says
#[derive(Default, Debug, PartialEq)]
pub struct Names {
    pub title: Option<String>,
    pub composer: Option<String>,
}

pub fn read_musicxml(data: &[u8]) -> Result<Score, String> {
    let root = open(data)?;
    score_of(&root)
}

pub fn names(data: &[u8]) -> Names {
    let Ok(root) = open(data) else { return Names::default() };
    let tidy = |text: &str| Some(text.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty());
    let title = root.find("work").and_then(|w| w.find("work-title")).and_then(|t| tidy(&t.text));
    let movement = root.find("movement-title").and_then(|t| tidy(&t.text));
    let creators = root.find("identification").into_iter().flat_map(|i| i.all("creator"));
    let composer = creators.filter(|c| c.get("type").is_none_or(|t| t.eq_ignore_ascii_case("composer"))).find_map(|c| tidy(&c.text));
    // a program's stand-in for a name nobody typed
    let real = |t: &String| !["title", "untitled", "untitled score", "composer", "composer / arranger"].contains(&t.to_lowercase().as_str());
    Names { title: title.filter(real).or(movement.filter(real)), composer: composer.filter(real) }
}

// ---- the file ----

/// one thing in the file, with what is inside it
#[derive(Default)]
struct El {
    name: String,
    attributes: Vec<(String, String)>,
    text: String,
    inside: Vec<El>,
}

impl El {
    fn get(&self, attribute: &str) -> Option<&str> {
        self.attributes.iter().find(|(name, _)| name == attribute).map(|(_, value)| value.as_str())
    }

    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a El> {
        self.inside.iter().filter(move |e| e.name == name)
    }

    fn find(&self, name: &str) -> Option<&El> {
        self.inside.iter().find(|e| e.name == name)
    }

    fn has(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    fn number(&self, name: &str) -> Option<f64> {
        self.find(name)?.text.trim().parse().ok().filter(|n: &f64| n.is_finite())
    }
}

fn open(data: &[u8]) -> Result<El, String> {
    if !data.starts_with(b"PK\x03\x04") {
        return parse(&as_text(data));
    }
    let broken = || "is packed in a way this app can't open".to_string();
    let read = |name: &str| utaext::one_file(data, LARGEST, |n| n == name).map_err(|_| broken());
    // the packing list says which file is the music
    let listed = read("META-INF/container.xml")?.and_then(|list| parse(&as_text(&list)).ok());
    let named = listed.as_ref().and_then(|list| list.find("rootfiles")?.find("rootfile")?.get("full-path"));
    let music = match named {
        Some(name) => read(name)?,
        None => utaext::one_file(data, LARGEST, |n| !n.starts_with("META-INF") && (n.ends_with(".xml") || n.ends_with(".musicxml"))).map_err(|_| broken())?,
    };
    parse(&as_text(&music.ok_or("has no music in it")?))
}

fn as_text(data: &[u8]) -> String {
    let wide = |pair: fn([u8; 2]) -> u16| {
        let units = data[2..].chunks_exact(2).map(|b| pair([b[0], b[1]]));
        char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
    };
    match data {
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        _ => match std::str::from_utf8(data) {
            Ok(text) => text.trim_start_matches('\u{FEFF}').to_string(),
            // old programs wrote Latin letters a byte each
            Err(_) => data.iter().map(|b| *b as char).collect(),
        },
    }
}

fn parse(text: &str) -> Result<El, String> {
    let broken = |_| "is damaged".to_string();
    let mut reader = Reader::from_str(text);
    // a file that forgets to close something is damaged, not another one
    let mut open: Vec<El> = vec![El::default()];
    loop {
        match reader.read_event().map_err(broken)? {
            Event::Start(e) => {
                if open.len() > DEEPEST {
                    return Err("is damaged".into());
                }
                open.push(element(&e));
            }
            Event::Empty(e) => {
                let made = element(&e);
                open.last_mut().ok_or("is damaged")?.inside.push(made);
            }
            Event::End(_) => {
                let done = open.pop().ok_or("is damaged")?;
                open.last_mut().ok_or("is damaged")?.inside.push(done);
            }
            Event::Text(t) => {
                if let (Some(e), Ok(t)) = (open.last_mut(), t.decode()) {
                    e.text.push_str(&t);
                }
            }
            Event::CData(t) => {
                if let (Some(e), Ok(t)) = (open.last_mut(), t.decode()) {
                    e.text.push_str(&t);
                }
            }
            Event::GeneralRef(r) => {
                let letter = match r.decode().as_deref() {
                    Ok("amp") => Some('&'),
                    Ok("lt") => Some('<'),
                    Ok("gt") => Some('>'),
                    Ok("quot") => Some('"'),
                    Ok("apos") => Some('\''),
                    _ => r.resolve_char_ref().ok().flatten(),
                };
                if let (Some(e), Some(letter)) = (open.last_mut(), letter) {
                    e.text.push(letter);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let mut outside = open.pop().filter(|_| open.is_empty()).ok_or("is damaged")?;
    if outside.inside.is_empty() { Err("is empty".into()) } else { Ok(outside.inside.swap_remove(0)) }
}

fn element(e: &quick_xml::events::BytesStart) -> El {
    let word = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let attributes = e.attributes().flatten().filter_map(|a| Some((word(a.key.local_name().as_ref()), a.normalized_value(XmlVersion::Implicit1_0).ok()?.into_owned())));
    El { name: word(e.local_name().as_ref()), attributes: attributes.collect(), ..Default::default() }
}

// ---- the music ----

#[derive(Clone)]
enum What {
    Note(Written),
    /// a strength, 0..1
    Loud(f32),
    /// getting louder (true) or softer from here on
    Swell(bool),
    SwellEnds,
    /// quarter notes a minute
    Tempo(f64),
    Pedal(bool),
}

#[derive(Clone)]
struct Written {
    length: i64,
    pitch: u8,
    /// counted from 1
    staff: usize,
    finger: Option<u8>,
    alter: i8,
    /// carried on from the note before, and into the one after
    from: bool,
    into: bool,
    /// how much of its length the key is held
    held: f32,
    /// struck harder than what is around it
    accent: f32,
    loud: Option<f32>,
}

/// one bar of one part
#[derive(Default)]
struct Bar {
    /// from the beginning of the bar, in order as they are written
    events: Vec<(i64, What)>,
    length: i64,
}

/// how the bars follow one another, from all parts together
#[derive(Default, Clone, Debug)]
struct Road {
    forward: bool,
    /// back to there, until it has been played this many times
    backward: Option<u32>,
    /// only the first time, only the second…
    ending: Vec<u32>,
    ending_stops: bool,
    segno: bool,
    coda: bool,
    da_capo: bool,
    dal_segno: bool,
    to_coda: bool,
    fine: bool,
}

/// what a part keeps from one bar to the next
struct State {
    divisions: f64,
    transpose: i32,
}

fn score_of(root: &El) -> Result<Score, String> {
    let bars_of: Vec<Vec<&El>> = match root.name.as_str() {
        "score-partwise" => root.all("part").map(|part| part.all("measure").collect()).collect(),
        // the same thing inside out
        "score-timewise" => {
            let bars: Vec<Vec<&El>> = root.all("measure").map(|bar| bar.all("part").collect()).collect();
            let parts = bars.iter().map(Vec::len).max().unwrap_or(0);
            (0..parts).map(|p| bars.iter().filter_map(|bar| bar.get(p).copied()).collect()).collect()
        }
        _ => return Err("isn't sheet music".into()),
    };
    let names: Vec<String> = root.find("part-list").into_iter().flat_map(|l| l.all("score-part")).map(|p| p.find("part-name").map_or(String::new(), |n| n.text.trim().to_string())).collect();
    let count = bars_of.iter().map(Vec::len).max().unwrap_or(0);

    let mut road = vec![Road::default(); count];
    let mut key: Option<i8> = None;
    let mut metres: Vec<Option<(u8, u8)>> = vec![None; count];
    let mut parts: Vec<(Vec<Bar>, Staves)> = Vec::new();
    for bars in &bars_of {
        let mut state = State { divisions: 1.0, transpose: 0 };
        let mut staves = Staves::default();
        let read = bars.iter().zip(&mut road).zip(&mut metres).map(|((bar, road), time)| {
            for attributes in bar.all("attributes") {
                staves.count = staves.count.max(attributes.number("staves").unwrap_or(1.0) as usize);
                for clef in attributes.all("clef") {
                    let staff = clef.get("number").and_then(|n| n.parse().ok()).unwrap_or(1);
                    let sign = clef.find("sign").map_or("", |s| s.text.trim());
                    if ["F", "G"].contains(&sign) && !staves.bass.iter().any(|(s, _)| *s == staff) {
                        staves.bass.push((staff, sign == "F"));
                    }
                }
                staves.elsewhere |= attributes.find("transpose").is_some_and(|t| t.number("chromatic").unwrap_or(0.0) != 0.0);
                // the page is written in one key: the one it opens in
                key = key.or_else(|| Some(attributes.find("key")?.number("fifths")?.clamp(-7.0, 7.0) as i8));
                *time = time.or_else(|| metre(attributes.find("time")?));
            }
            read_bar(bar, &mut state, road)
        });
        let read = read.collect();
        parts.push((read, staves));
    }
    // a singer above a piano is for somebody else
    if parts.iter().any(|(_, staves)| staves.count > 1) {
        parts.retain(|(_, staves)| staves.count > 1);
    }

    let time_sig = metres.iter().flatten().next().copied().unwrap_or((4, 2));
    let mut now = time_sig;
    let metres: Vec<(u8, u8)> = metres.into_iter().map(|m| {
        now = m.unwrap_or(now);
        now
    }).collect();
    let full = |i: usize| (QUARTER * 4 * metres[i].0 as i64) >> metres[i].1;
    let lengths: Vec<i64> = (0..count)
        .map(|i| parts.iter().filter_map(|(bars, _)| bars.get(i)).map(|b| b.length).max().filter(|l| *l > 0).unwrap_or_else(|| full(i)))
        .collect();
    let order = travel(&road);
    // A bar that isn't full at the very beginning leads into the first whole
    // one. It is put at the end of a bar of its own, where the page has it.
    let first = order.first().map_or(0, |i| lengths[*i]);
    let upbeat = match order[..] {
        [a, b, ..] if first < full(a) && lengths[b] >= full(b) => full(a) - first,
        _ => 0,
    };
    let mut starts = Vec::with_capacity(order.len());
    let mut at = upbeat;
    for i in &order {
        starts.push(at);
        at += lengths[*i];
    }
    let end = at;

    let tick = |at: i64| ((at * DIVISION + QUARTER / 2).div_euclid(QUARTER)).max(0) as u64;
    let mut tempos: Vec<(u64, u32)> = Vec::new();
    for (bars, _) in &parts {
        for (at, what) in played(bars, &order, &starts) {
            if let What::Tempo(speed) = what {
                tempos.push((tick(at), (60e6 / speed).clamp(1.0, 16_000_000.0) as u32));
            }
        }
    }
    // the first part has the say
    tempos.sort_by_key(|(tick, _)| *tick);
    tempos.dedup_by_key(|(tick, _)| *tick);
    // whatever comes before the first of them goes as fast
    match tempos.first_mut() {
        Some(first) => first.0 = 0,
        None => tempos.push((0, 500_000)),
    }
    // A bar broken by a repeat sign comes in two halves, and so do the end of a
    // piece and the upbeat it goes back to. They are one again here.
    let mut bars: Vec<(u64, (u8, u8))> = Vec::new();
    let mut within = 0;
    for (k, i) in order.iter().enumerate() {
        within += lengths[*i] + if k == 0 { upbeat } else { 0 };
        if bars.last().is_some_and(|bar| bar.1 == metres[*i]) && within <= full(*i) {
            continue;
        }
        bars.push((if k == 0 { 0 } else { tick(starts[k]) }, metres[*i]));
        within = lengths[*i] + if k == 0 { upbeat } else { 0 };
    }
    let even = tick(full(order.first().copied().unwrap_or(0)));
    if bars.iter().enumerate().all(|(i, (at, metre))| *at == i as u64 * even && *metre == time_sig) {
        bars.clear();
    }
    let seconds = |tick: u64| tick_seconds(&tempos, DIVISION as u16, tick);

    let bass = parts.iter().enumerate().flat_map(|(p, (_, staves))| staves.bass.iter().map(move |(staff, low)| (track_of(p, *staff), *low))).collect();
    let mut notes: Vec<Note> = Vec::new();
    let mut track_names = Vec::new();
    let mut feet: Vec<(f32, f32)> = Vec::new();
    for (p, (bars, staves)) in parts.iter().enumerate() {
        let events = played(bars, &order, &starts);
        let loudness = Loudness::of(&events, end);
        let pedal = pedalled(&events, end);
        feet.extend(pedal.iter().map(|(down, up)| (seconds(tick(*down)), seconds(tick(*up)))));
        let mut mine: Vec<(i64, i64, &Written)> = Vec::new();
        // notes that are carried on, by their key and staff
        let mut carried: Vec<usize> = Vec::new();
        for (at, what) in &events {
            let What::Note(note) = what else { continue };
            if *at < 0 {
                continue;
            }
            let before = carried.iter().position(|i| {
                let (from, length, other) = &mine[*i];
                note.from && other.pitch == note.pitch && other.staff == note.staff && (from + length - at).abs() < QUARTER / 64
            });
            match before {
                Some(which) => {
                    let i = carried[which];
                    mine[i].1 += note.length;
                    if !note.into {
                        carried.swap_remove(which);
                    }
                }
                None => {
                    if note.into {
                        carried.push(mine.len());
                    }
                    mine.push((*at, note.length, note));
                }
            }
        }
        if !mine.is_empty() {
            track_names.push(names.get(p).cloned().unwrap_or_default());
        }
        for (at, length, note) in mine {
            let (on, off) = (tick(at), tick(at + length).max(tick(at) + 1));
            let (t, whole) = (seconds(on), seconds(off) - seconds(on));
            let d = (whole * note.held).max(0.03);
            // the pedal keeps it sounding after the key is let go
            let let_go = at + (length as f32 * note.held) as i64;
            let ring = pedal.iter().find(|(down, up)| *down <= let_go && let_go < *up).map_or(d, |(_, up)| (seconds(tick(*up)) - t).max(d));
            let v = (note.loud.unwrap_or_else(|| loudness.at(at)) + note.accent).clamp(0.08, 1.0);
            notes.push(Note {
                t: round(t),
                d: round(d),
                s: round(ring),
                p: note.pitch,
                v: (v * 1000.0).round() / 1000.0,
                hand: if staves.count > 1 && note.staff > 1 || staves.count <= 1 && staves.bass.contains(&(1, true)) { Hand::L } else { Hand::R },
                track: track_of(p, note.staff),
                tick_on: on,
                tick_off: off,
                finger: note.finger,
                // an instrument that sounds elsewhere is spelled by the key
                alter: Some(note.alter).filter(|_| !staves.elsewhere),
                soft: false,
                half: None,
            });
        }
    }
    if notes.is_empty() {
        return Err("has no piano notes in it".into());
    }
    hands_by_height(&mut notes, &parts.iter().map(|(_, staves)| staves.count).collect::<Vec<_>>());
    let notes = one_key_at_a_time(notes);
    let duration = notes.iter().map(|n| n.t + n.s).fold(0f32, f32::max);
    Ok(Score { notes, division: DIVISION as u16, tempo_map: tempos, key_sig: key.unwrap_or(0), time_sig, bars, bass, track_names, duration, asks: Default::default(), pedal: steps(feet, 127) })
}

/// how many staves a part has, and how they are written
#[derive(Default)]
struct Staves {
    count: usize,
    /// for each staff the clef it begins in: the bass, or the treble
    bass: Vec<(usize, bool)>,
    /// it sounds higher or lower than it is written
    elsewhere: bool,
}

fn track_of(part: usize, staff: usize) -> usize {
    part * 8 + staff.min(8)
}

fn round(seconds: f32) -> f32 {
    (seconds * 10000.0).round() / 10000.0
}

/// Parts of one staff each, and all in the same clef, say nothing about hands.
/// The lower ones are the left hand's, as in a MIDI file.
fn hands_by_height(notes: &mut [Note], staves: &[usize]) {
    if staves.len() < 2 || staves.iter().any(|count| *count > 1) || notes.iter().any(|n| n.hand != notes[0].hand) {
        return;
    }
    let mut parts: std::collections::BTreeMap<usize, (f64, f64)> = Default::default();
    for n in notes.iter() {
        let sum = parts.entry(n.track).or_default();
        *sum = (sum.0 + n.p as f64, sum.1 + 1.0);
    }
    let mean = |track: usize| parts.get(&track).map_or(0.0, |(sum, count)| sum / count);
    let means = || parts.keys().map(|t| mean(*t));
    let middle = (means().fold(f64::INFINITY, f64::min) + means().fold(f64::NEG_INFINITY, f64::max)) / 2.0;
    for n in notes.iter_mut() {
        n.hand = if mean(n.track) < middle { Hand::L } else { Hand::R };
    }
}

/// "3+2" over 8 is five of them
fn metre(time: &El) -> Option<(u8, u8)> {
    let beats: u32 = time.find("beats")?.text.split('+').map(|n| n.trim().parse::<u32>().unwrap_or(0)).sum();
    let unit: u32 = time.find("beat-type")?.text.trim().parse().ok()?;
    ((1..=32).contains(&beats) && unit.is_power_of_two() && unit <= 32).then(|| (beats as u8, unit.trailing_zeros() as u8))
}

/// every event of a part in the order it is heard, from the beginning of the
/// piece
fn played(bars: &[Bar], order: &[usize], starts: &[i64]) -> Vec<(i64, What)> {
    let there = order.iter().zip(starts).filter_map(|(i, start)| Some((bars.get(*i)?, *start)));
    there.flat_map(|(bar, start)| bar.events.iter().map(move |(at, what)| (start + at, what.clone()))).collect()
}

fn read_bar(bar: &El, state: &mut State, road: &mut Road) -> Bar {
    let mut out = Bar::default();
    let (mut now, mut last) = (0i64, 0i64);
    // small notes waiting for the one they lead to, those struck together
    let mut graces: Vec<Vec<Written>> = Vec::new();
    for e in &bar.inside {
        let units = |divisions: f64| (e.number("duration").unwrap_or(0.0).max(0.0) * QUARTER as f64 / divisions).round().min(LONGEST as f64) as i64;
        match e.name.as_str() {
            "attributes" => {
                if let Some(divisions) = e.number("divisions").filter(|d| *d > 0.0) {
                    state.divisions = divisions;
                }
                if let Some(transpose) = e.find("transpose") {
                    state.transpose = (transpose.number("chromatic").unwrap_or(0.0) + 12.0 * transpose.number("octave-change").unwrap_or(0.0)) as i32;
                }
            }
            "backup" => {
                lead_in(&mut graces, now, &mut out);
                now = (now - units(state.divisions)).max(0);
            }
            "forward" => {
                lead_in(&mut graces, now, &mut out);
                now = (now + units(state.divisions)).min(LONGEST);
            }
            "note" => {
                let chord = e.has("chord");
                let note = written(e, state.transpose);
                if e.has("grace") {
                    if let Some(note) = note {
                        match graces.last_mut().filter(|_| chord) {
                            Some(together) => together.push(note),
                            None => graces.push(vec![note]),
                        }
                    }
                    continue;
                }
                let length = units(state.divisions);
                if !chord {
                    lead_in(&mut graces, now, &mut out);
                    last = now;
                    now = (now + length).min(LONGEST);
                }
                if let Some(note) = note.filter(|_| length > 0) {
                    out.events.push((last, What::Note(Written { length, ..note })));
                }
            }
            "direction" => {
                for kind in e.all("direction-type") {
                    direction(kind, now, &mut out);
                }
                if let Some(sound) = e.find("sound") {
                    signs(sound, now, &mut out, road);
                } else if let Some(speed) = e.all("direction-type").find_map(|d| metronome(d.find("metronome")?)) {
                    out.events.push((now, What::Tempo(speed)));
                }
            }
            "sound" => signs(e, now, &mut out, road),
            "barline" => {
                if let Some(repeat) = e.find("repeat") {
                    match repeat.get("direction") {
                        Some("forward") => road.forward = true,
                        _ => road.backward = Some(repeat.get("times").and_then(|n| n.parse().ok()).unwrap_or(2)),
                    }
                }
                if let Some(ending) = e.find("ending") {
                    match ending.get("type") {
                        Some("start") => road.ending = ending.get("number").unwrap_or("1").split([',', ' ']).filter_map(|n| n.trim().trim_end_matches('.').parse().ok()).collect(),
                        _ => road.ending_stops = true,
                    }
                }
            }
            _ => {}
        }
        out.length = out.length.max(now);
    }
    lead_in(&mut graces, now, &mut out);
    out
}

/// Small notes take their time from what comes before: they are played one
/// after another, just ahead of `at`.
fn lead_in(graces: &mut Vec<Vec<Written>>, at: i64, out: &mut Bar) {
    let count = graces.len() as i64;
    let each = (QUARTER / 8).min(QUARTER / 2 / count.max(1));
    for (i, together) in graces.drain(..).enumerate() {
        for note in together {
            out.events.push((at - (count - i as i64) * each, What::Note(Written { length: each, ..note })));
        }
    }
}

/// `None` for a rest, a drum, or a small note printed only as a cue
fn written(e: &El, transpose: i32) -> Option<Written> {
    if e.has("cue") {
        return None;
    }
    let pitch = e.find("pitch")?;
    let letter = match pitch.find("step")?.text.trim() {
        "C" => 0,
        "D" => 2,
        "E" => 4,
        "F" => 5,
        "G" => 7,
        "A" => 9,
        "B" => 11,
        _ => return None,
    };
    let alter = pitch.number("alter").unwrap_or(0.0).round().clamp(-2.0, 2.0) as i8;
    let key = pitch.number("octave")? as i32 * 12 + 12 + letter + alter as i32 + transpose;
    let notations = || e.all("notations");
    let marks = || notations().flat_map(|n| n.all("articulations"));
    let tie = |kind: &str| e.all("tie").any(|t| t.get("type") == Some(kind));
    let finger = notations().flat_map(|n| n.all("technical")).flat_map(|t| t.all("fingering")).filter(|f| f.get("substitution") != Some("yes"));
    Some(Written {
        length: 0,
        // a piano has no others
        pitch: u8::try_from(key).ok().filter(|p| (21..=108).contains(p))?,
        staff: e.number("staff").map_or(1, |n| n.max(1.0) as usize),
        finger: finger.filter_map(|f| f.text.trim().chars().next()?.to_digit(10)).map(|n| n as u8).find(|n| (1..=5).contains(n)),
        alter,
        from: tie("stop"),
        into: tie("start"),
        held: if marks().any(|m| m.has("staccatissimo")) { 0.3 } else if marks().any(|m| m.has("staccato")) { 0.5 } else { 1.0 },
        accent: if marks().any(|m| m.has("strong-accent")) { 0.16 } else if marks().any(|m| m.has("accent")) { 0.1 } else { 0.0 },
        loud: e.get("dynamics").and_then(|d| d.parse::<f32>().ok()).filter(|d| d.is_finite()).map(|d| d * 90.0 / 100.0 / 127.0),
    })
}

fn direction(kind: &El, now: i64, out: &mut Bar) {
    for dynamics in kind.all("dynamics") {
        let loud = match dynamics.inside.first().map(|d| d.name.as_str()) {
            Some("pppp" | "ppppp" | "pppppp") => 0.12,
            Some("ppp") => 0.18,
            Some("pp") => 0.28,
            Some("p") => 0.39,
            Some("mp") => 0.5,
            Some("mf") => 0.62,
            Some("f") => 0.74,
            Some("ff") => 0.86,
            Some("fff") => 0.94,
            Some("ffff" | "fffff" | "ffffff") => 1.0,
            // loud at once and then not, and the like: left to the notes
            _ => continue,
        };
        out.events.push((now, What::Loud(loud)));
    }
    if let Some(wedge) = kind.find("wedge") {
        match wedge.get("type") {
            Some("crescendo") => out.events.push((now, What::Swell(true))),
            Some("diminuendo") => out.events.push((now, What::Swell(false))),
            Some("stop") => out.events.push((now, What::SwellEnds)),
            _ => {}
        }
    }
    if let Some(pedal) = kind.find("pedal") {
        match pedal.get("type") {
            Some("start" | "sostenuto" | "resume") => out.events.push((now, What::Pedal(true))),
            Some("stop" | "discontinue") => out.events.push((now, What::Pedal(false))),
            Some("change") => out.events.extend([(now, What::Pedal(false)), (now, What::Pedal(true))]),
            _ => {}
        }
    }
}

/// what a file says for players rather than for readers
fn signs(sound: &El, now: i64, out: &mut Bar, road: &mut Road) {
    if let Some(speed) = sound.get("tempo").and_then(|t| t.parse().ok()).filter(|t: &f64| t.is_finite() && *t > 0.0) {
        out.events.push((now, What::Tempo(speed)));
    }
    road.segno |= sound.get("segno").is_some();
    road.coda |= sound.get("coda").is_some();
    road.da_capo |= sound.get("dacapo") == Some("yes");
    road.dal_segno |= sound.get("dalsegno").is_some();
    road.to_coda |= sound.get("tocoda").is_some();
    road.fine |= sound.get("fine").is_some();
}

/// quarter notes a minute, from "♩. = 60"
fn metronome(e: &El) -> Option<f64> {
    let quarters = match e.find("beat-unit")?.text.trim() {
        "whole" => 4.0,
        "half" => 2.0,
        "quarter" => 1.0,
        "eighth" => 0.5,
        "16th" => 0.25,
        _ => return None,
    };
    let dots = e.all("beat-unit-dot").count() as i32;
    // "ca. 80" and "80-92" have the number in front somewhere
    let text = &e.find("per-minute")?.text;
    let speed: f64 = text.split(|c: char| !c.is_ascii_digit() && c != '.').find_map(|n| n.parse().ok())?;
    Some(speed * quarters * (2.0 - 0.5f64.powi(dots))).filter(|s| *s > 0.0)
}

/// which bar follows which
fn travel(road: &[Road]) -> Vec<usize> {
    // an ending covers the bars up to where it stops
    let mut endings: Vec<Vec<u32>> = Vec::with_capacity(road.len());
    let mut open: Vec<u32> = Vec::new();
    for bar in road {
        if !bar.ending.is_empty() {
            open = bar.ending.clone();
        }
        endings.push(open.clone());
        if bar.ending_stops {
            open.clear();
        }
    }
    let mut out = Vec::new();
    let (mut i, mut section, mut pass) = (0, 0, 1);
    // after "from the beginning" or "from the sign", nothing is repeated again
    let mut again = false;
    while let Some(bar) = road.get(i).filter(|_| out.len() < MOST_BARS) {
        if bar.forward && section != i {
            (section, pass) = (i, if again { 2 } else { 1 });
        }
        if !endings[i].is_empty() && !endings[i].contains(&pass) {
            i += 1;
            continue;
        }
        out.push(i);
        if again && bar.fine {
            break;
        }
        if again && bar.to_coda {
            if let Some(coda) = (i + 1..road.len()).find(|j| road[*j].coda) {
                (i, section) = (coda, coda);
                continue;
            }
        }
        if let Some(times) = bar.backward.filter(|_| !again) {
            // under a first ending, there is a second to come
            let times = endings[i].iter().max().map_or(times, |last| last + 1);
            if pass < times {
                (i, pass) = (section, pass + 1);
                continue;
            }
            (section, pass) = (i + 1, 1);
        } else if !endings[i].is_empty() && endings.get(i + 1).is_none_or(Vec::is_empty) {
            (section, pass) = (i + 1, 1);
        }
        if !again && (bar.da_capo || bar.dal_segno) {
            again = true;
            i = if bar.da_capo { 0 } else { (0..=i).rev().find(|j| road[*j].segno).unwrap_or(0) };
            (section, pass) = (i, 2);
            continue;
        }
        i += 1;
    }
    out
}

/// how loud a part is meant to be at any moment
struct Loudness {
    marks: Vec<(i64, f32)>,
    /// from, to, and how loud it has become by then
    swells: Vec<(i64, i64, f32)>,
}

impl Loudness {
    fn of(events: &[(i64, What)], end: i64) -> Self {
        let mut marks: Vec<(i64, f32)> = events.iter().filter_map(|(at, what)| if let What::Loud(v) = what { Some((*at, *v)) } else { None }).collect();
        marks.sort_by_key(|(at, _)| *at);
        let mut spans: Vec<(i64, i64, bool)> = Vec::new();
        let mut open: Option<(i64, bool)> = None;
        for (at, what) in events {
            let next = match what {
                What::Swell(up) => Some((*at, *up)),
                What::SwellEnds => None,
                _ => continue,
            };
            if let Some((from, up)) = std::mem::replace(&mut open, next).filter(|(from, _)| from < at) {
                spans.push((from, *at, up));
            }
        }
        spans.extend(open.filter(|(from, _)| *from < end).map(|(from, up)| (from, end, up)));
        let mut out = Loudness { marks, swells: Vec::new() };
        for (from, to, up) in spans {
            let start = out.at(from);
            // what is written where it ends, or a step louder or softer
            let written = out.marks.iter().find(|(at, _)| (to - QUARTER..=to + QUARTER * 2).contains(at)).map(|(_, v)| *v);
            let goal = written.filter(|v| (*v > start) == up).unwrap_or((start + if up { 0.14 } else { -0.14 }).clamp(0.12, 1.0));
            if written.is_none() {
                let place = out.marks.partition_point(|(at, _)| *at <= to);
                out.marks.insert(place, (to, goal));
            }
            out.swells.push((from, to, goal));
        }
        out
    }

    fn at(&self, at: i64) -> f32 {
        let standing = |at: i64| self.marks[..self.marks.partition_point(|(m, _)| *m <= at)].last().map_or(0.63, |(_, v)| *v);
        match self.swells.iter().find(|(from, to, _)| (*from..*to).contains(&at)) {
            Some((from, to, goal)) => {
                let start = standing(*from);
                start + (goal - start) * (at - from) as f32 / (to - from) as f32
            }
            None => standing(at),
        }
    }
}

/// from when to when the pedal is down
fn pedalled(events: &[(i64, What)], end: i64) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    let mut down: Option<i64> = None;
    for (at, what) in events {
        match what {
            What::Pedal(true) => down = down.or(Some(*at)),
            What::Pedal(false) => out.extend(down.take().map(|from| (from, *at))),
            _ => {}
        }
    }
    out.extend(down.map(|from| (from, end)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a whole file around these bars, each of them the inside of a measure
    fn file(parts: &[&[&str]]) -> String {
        let list: String = (1..=parts.len()).map(|p| format!("<score-part id=\"P{p}\"><part-name>Part {p}</part-name></score-part>")).collect();
        let bars = |bars: &[&str]| -> String { bars.iter().enumerate().map(|(i, b)| format!("<measure number=\"{}\">{b}</measure>", i + 1)).collect() };
        let parts: String = parts.iter().enumerate().map(|(p, b)| format!("<part id=\"P{}\">{}</part>", p + 1, bars(b))).collect();
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" \"http://www.musicxml.org/dtds/partwise.dtd\">\n<score-partwise version=\"4.0\"><part-list>{list}</part-list>{parts}</score-partwise>")
    }

    /// "C4" for `length` divisions, with whatever else is in it
    fn note(key: &str, length: u32, more: &str) -> String {
        let (step, octave) = key.split_at(key.len() - 1);
        let alter = if step.ends_with('#') { "<alter>1</alter>" } else { "" };
        format!("<note><pitch><step>{}</step>{alter}<octave>{octave}</octave></pitch><duration>{length}</duration>{more}</note>", &step[..1])
    }

    const FOUR: &str = "<attributes><divisions>2</divisions><key><fifths>1</fifths></key><time><beats>4</beats><beat-type>4</beat-type></time></attributes>";

    fn read(parts: &[&[&str]]) -> Score {
        read_musicxml(file(parts).as_bytes()).unwrap()
    }

    /// (tick, length, key)
    fn keys(score: &Score) -> Vec<(u64, u64, u8)> {
        score.notes.iter().map(|n| (n.tick_on, n.tick_off - n.tick_on, n.p)).collect()
    }

    #[test]
    fn two_staves_are_two_hands() {
        let right = [note("G4", 4, "<staff>1</staff><notations><technical><fingering>3</fingering></technical></notations>"), note("C5", 4, "<staff>1</staff>"), note("E5", 4, "<chord/><staff>1</staff>")].concat();
        let left = [note("C3", 4, "<staff>2</staff>"), "<note><rest/><duration>2</duration><staff>2</staff></note>".into(), note("F#3", 2, "<staff>2</staff>")].concat();
        let bar = format!("{FOUR}<attributes><staves>2</staves></attributes>{right}<backup><duration>8</duration></backup>{left}");
        let score = read(&[&[&bar]]);
        assert_eq!(keys(&score), [(0, 960, 48), (0, 960, 67), (960, 960, 72), (960, 960, 76), (1440, 480, 54)]);
        assert_eq!(score.notes.iter().map(|n| n.hand).collect::<Vec<_>>(), [Hand::L, Hand::R, Hand::R, Hand::R, Hand::L]);
        assert_eq!((score.notes[0].finger, score.notes[1].finger), (None, Some(3)));
        assert_eq!((score.key_sig, score.time_sig, score.duration), (1, (4, 2), 2.0));
        assert!(score.bars.is_empty());
    }

    #[test]
    fn ties_join_and_divisions_change() {
        let one = format!("{FOUR}{}{}", note("C4", 4, ""), note("D4", 4, "<tie type=\"start\"/>"));
        // from here on a quarter is six
        let two = format!("<attributes><divisions>6</divisions></attributes>{}{}", note("D4", 12, "<tie type=\"stop\"/><tie type=\"start\"/>"), note("E4", 12, ""));
        // carried on by a sign that leads nowhere, so struck again
        let three = note("D4", 24, "<tie type=\"stop\"/>");
        assert_eq!(keys(&read(&[&[&one, &two, &three]])), [(0, 960, 60), (960, 1920, 62), (2880, 960, 64), (3840, 1920, 62)]);
    }

    #[test]
    fn an_upbeat_ends_where_the_first_bar_begins() {
        let three = FOUR.replace("<beats>4", "<beats>3");
        let up = format!("{three}{}", note("G4", 2, ""));
        let bar = note("C5", 6, "");
        let score = read(&[&[&up, &bar, &bar]]);
        assert_eq!(keys(&score), [(960, 480, 67), (1440, 1440, 72), (2880, 1440, 72)]);
        assert_eq!(crate::render::sheet_model::engrave(&score).notes.iter().map(|n| (n.measure, n.pos)).collect::<Vec<_>>(), [(0, 2.0 / 3.0), (1, 0.0), (2, 0.0)]);
        // a piece of a single short bar just begins
        assert_eq!(keys(&read(&[&[&up]])), [(0, 480, 67)]);
    }

    #[test]
    fn metres_change_on_the_way() {
        let bar = |beats: u32, key: &str| format!("<attributes><divisions>2</divisions><time><beats>{beats}</beats><beat-type>4</beat-type></time></attributes>{}", note(key, beats * 2, ""));
        let score = read(&[&[&bar(4, "C4"), &bar(3, "D4"), &note("E4", 6, ""), &bar(4, "F4")]]);
        assert_eq!(score.bars, [(0, (4, 2)), (1920, (3, 2)), (3360, (3, 2)), (4800, (4, 2))]);
        let eng = crate::render::sheet_model::engrave(&score);
        assert!(eng.notes.iter().enumerate().all(|(i, n)| n.measure == i && n.pos == 0.0));
        assert_eq!((eng.bars, eng.new_metre(1), eng.new_metre(2), eng.new_metre(3)), (4, true, false, true));
    }

    #[test]
    fn repeats_and_endings_are_played_out() {
        let bar = |key: &str, more: &str| format!("{more}{}", note(key, 8, ""));
        let end = |more: &str| format!("<barline location=\"right\">{more}</barline>");
        let back = "<repeat direction=\"backward\"/>";
        let a = bar("A4", FOUR);
        let b = bar("B4", "<barline location=\"left\"><ending number=\"1\" type=\"start\"/></barline>") + &end(&format!("<ending number=\"1\" type=\"stop\"/>{back}"));
        let c = bar("C5", "<barline location=\"left\"><ending number=\"2\" type=\"start\"/></barline>") + &end("<ending number=\"2\" type=\"discontinue\"/>");
        let d = bar("D5", "<barline location=\"left\"><repeat direction=\"forward\"/></barline>") + &end(back);
        let e = bar("E5", "");
        let played: Vec<u8> = read(&[&[&a, &b, &c, &d, &e]]).notes.iter().map(|n| n.p).collect();
        assert_eq!(played, [69, 71, 69, 72, 74, 74, 76]);
    }

    #[test]
    fn da_capo_and_coda() {
        let bar = |sounds: &str| Road { fine: sounds.contains("fine"), da_capo: sounds.contains("dc"), dal_segno: sounds.contains("ds"), segno: sounds.contains("segno"), to_coda: sounds.contains("to"), coda: sounds.contains("coda"), backward: sounds.contains("back").then_some(2), ..Default::default() };
        let road = |bars: &[&str]| travel(&bars.iter().map(|b| bar(b)).collect::<Vec<_>>());
        assert_eq!(road(&["back", "fine", "", "dc"]), [0, 0, 1, 2, 3, 0, 1], "to the end, without repeats");
        assert_eq!(road(&["", "segno", "to", "ds", "coda", ""]), [0, 1, 2, 3, 1, 2, 4, 5]);
        assert_eq!(road(&["back"]), [0, 0]);
        // three times, and one that never ends
        let thrice = travel(&[Road { backward: Some(3), ..Default::default() }]);
        assert_eq!(thrice, [0, 0, 0]);
        assert_eq!(travel(&[Road { backward: Some(u32::MAX), ..Default::default() }]).len(), MOST_BARS);
    }

    #[test]
    fn tempo_loudness_pedal_and_touch() {
        let mark = |inside: &str, sound: &str| format!("<direction><direction-type>{inside}</direction-type>{sound}</direction>");
        let bar = [
            FOUR,
            &mark("<metronome><beat-unit>quarter</beat-unit><beat-unit-dot/><per-minute>40</per-minute></metronome>", ""),
            &mark("<dynamics><p/></dynamics>", ""),
            &mark("<pedal type=\"start\"/>", ""),
            &note("C4", 2, "<notations><articulations><staccato/></articulations></notations>"),
            &mark("<wedge type=\"crescendo\"/>", ""),
            &note("D4", 2, ""),
            &note("E4", 2, "<notations><articulations><accent/></articulations></notations>"),
            &mark("<pedal type=\"stop\"/>", ""),
            &mark("<wedge type=\"stop\"/><dynamics><f/></dynamics>", "<sound tempo=\"120\"/>"),
            &note("F4", 2, ""),
        ]
        .concat();
        let score = read(&[&[&bar]]);
        // a dotted quarter at 40 is a quarter at 60
        assert_eq!(score.tempo_map, [(0, 1_000_000), (1440, 500_000)]);
        assert_eq!(score.notes.iter().map(|n| (n.t, n.d, n.s)).collect::<Vec<_>>(), [(0.0, 0.5, 3.0), (1.0, 1.0, 2.0), (2.0, 1.0, 1.0), (3.0, 0.5, 0.5)]);
        let loud: Vec<f32> = score.notes.iter().map(|n| n.v).collect();
        assert_eq!((loud[0], loud[1], loud[3]), (0.39, 0.39, 0.74));
        assert!((loud[2] - (0.39 + 0.175 + 0.1)).abs() < 0.002, "halfway there, and struck harder: {}", loud[2]);
        assert_eq!(keys(&score)[0].1, 480, "it is still written as a quarter");
    }

    #[test]
    fn small_notes_come_just_before() {
        let small = |key: &str, more: &str| note(key, 0, &format!("<grace/>{more}")).replace("<duration>0</duration>", "");
        let bar = [FOUR, &small("B4", ""), &note("C5", 4, ""), &small("D5", ""), &small("E5", ""), &note("C5", 4, "")].concat();
        // there is no time before the very first note
        assert_eq!(keys(&read(&[&[&bar]])), [(0, 960, 72), (840, 60, 74), (900, 60, 76), (960, 960, 72)]);
    }

    #[test]
    fn the_piano_out_of_several_parts() {
        let voice = format!("{FOUR}{}", note("A4", 8, ""));
        let piano = format!("{FOUR}<attributes><staves>2</staves></attributes>{}<backup><duration>8</duration></backup>{}", note("C5", 8, "<staff>1</staff>"), note("C3", 8, "<staff>2</staff>"));
        let score = read(&[&[&voice], &[&piano]]);
        assert_eq!(score.notes.iter().map(|n| n.p).collect::<Vec<_>>(), [48, 72]);
        // a duet of single staves: the lower one is the left hand
        let low = format!("{FOUR}{}", note("E4", 8, ""));
        assert_eq!(read(&[&[&voice], &[&low]]).notes.iter().map(|n| (n.p, n.hand)).collect::<Vec<_>>(), [(64, Hand::L), (69, Hand::R)]);
    }

    #[test]
    fn names_packed_and_unusual_files() {
        let bar = format!("{FOUR}{}", note("C4", 8, ""));
        let head = "<work><work-title>Song &amp; Dance &#8470; 1</work-title></work><identification><creator type=\"lyricist\">X</creator><creator type=\"composer\">Clara  Schumann</creator></identification><part-list>";
        let plain = file(&[&[&bar]]).replace("<part-list>", head);
        let expected = Names { title: Some("Song & Dance № 1".into()), composer: Some("Clara Schumann".into()) };
        assert_eq!(names(plain.as_bytes()), expected);
        assert_eq!(names(file(&[&[&bar]]).replace("<part-list>", "<work><work-title>Untitled score</work-title></work><part-list>").as_bytes()), Names::default());

        let list = "<container><rootfiles><rootfile full-path=\"music/score.xml\"/></rootfiles></container>";
        let packed = utaext::tests::zip(&[("META-INF/container.xml", list.as_bytes(), 0), ("other.xml", b"<x/>", 0), ("music/score.xml", plain.as_bytes(), 0)]);
        let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain(plain.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        for data in [plain.as_bytes(), &packed, &wide] {
            assert!(is_musicxml(data));
            assert_eq!(names(data), expected);
            assert_eq!(read_musicxml(data).unwrap().notes.len(), 1);
        }
        assert!(!is_musicxml(b"MThd") && !is_musicxml(b"") && !is_musicxml(b"hello"));
    }

    #[test]
    fn broken_files_are_refused() {
        let good = file(&[&[&format!("{FOUR}{}", note("C4", 8, ""))]]);
        for bad in ["<a>", "<", "<html><body/></html>", &good[..good.len() / 2], &"<a>".repeat(5000), &good.replace("<pitch>", "<rest/><pitched>").replace("</pitch>", "</pitched>")] {
            assert!(read_musicxml(bad.as_bytes()).is_err(), "{}", &bad[..bad.len().min(60)]);
        }
        assert!(read_musicxml(b"PK\x03\x04 and nothing else").is_err());
        // numbers that make no sense
        let odd = good.replace("<duration>8", "<duration>1e300").replace("<divisions>2", "<divisions>0");
        let _ = read_musicxml(odd.as_bytes());
        // cut anywhere, it is refused or read, never worse
        for cut in (0..good.len()).step_by(7) {
            let _ = read_musicxml(&good.as_bytes()[..cut]);
        }
    }

    #[test]
    fn spelled_and_written_as_in_the_file() {
        let sharp = "<attributes><divisions>2</divisions><staves>2</staves><clef number=\"1\"><sign>G</sign></clef><clef number=\"2\"><sign>F</sign></clef></attributes>";
        let bar = format!("{sharp}{}<backup><duration>8</duration></backup>{}", note("D#5", 8, "<staff>1</staff>"), note("D4", 8, "<staff>2</staff>"));
        let eng = crate::render::sheet_model::engrave(&read(&[&[&bar]]));
        assert_eq!(eng.bass, [false, true], "high as it lies, the left hand is written in the bass clef");
        // by the key alone it would be an E flat
        assert_eq!(eng.notes.iter().map(|n| (n.step % 7, n.alter)).collect::<Vec<_>>(), [(1, 1), (1, 0)]);
    }
}
