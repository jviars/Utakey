//! Writes what was heard as a MIDI file, a track for each hand.

use crate::heard::Heard;
use crate::page::{Page, BEAT};

fn number(out: &mut Vec<u8>, n: u32) {
    for shift in [21, 14, 7] {
        if n >> shift > 0 {
            out.push((n >> shift) as u8 & 0x7f | 0x80);
        }
    }
    out.push(n as u8 & 0x7f);
}

/// what happens when, in any order. At one moment the lower rank comes first
fn track(mut events: Vec<(u32, u8, Vec<u8>)>) -> Vec<u8> {
    events.sort_by_key(|e| (e.0, e.1));
    let (mut body, mut at) = (Vec::new(), 0);
    for (tick, _, bytes) in events {
        number(&mut body, tick - at);
        body.extend(bytes);
        at = tick;
    }
    body.extend([0, 0xff, 0x2f, 0]);
    let mut out = b"MTrk".to_vec();
    out.extend((body.len() as u32).to_be_bytes());
    out.extend(body);
    out
}

fn named(kind: u8, text: &str) -> Vec<u8> {
    let mut out = vec![0xff, kind];
    number(&mut out, text.len() as u32);
    out.extend(text.as_bytes());
    out
}

pub fn write(heard: &Heard, page: &Page) -> Vec<u8> {
    let places = &page.places;
    // where on the page a moment falls. After the last place it goes on as before
    let tick = |t: f32| {
        let i = places.partition_point(|p| p.1 <= t).clamp(1, places.len() - 1);
        let ((from, a), (to, b)) = (places[i - 1], places[i]);
        (from as f32 + (t - a) / (b - a) * (to - from) as f32).round().max(0.0) as u32
    };
    let mut score = vec![(0, 0, vec![0xff, 0x58, 4, page.bar as u8, 2, 24, 8]), (0, 0, vec![0xff, 0x59, 2, page.key as u8, page.minor as u8])];
    // from the exact places, so that rounding doesn't add up
    let mut at = places[0].1 as f64;
    for pair in places.windows(2) {
        let long = (pair[1].0 - pair[0].0) as f64 / BEAT as f64;
        let micros = (((pair[1].1 as f64 - at) / long * 1e6).round() as u32).clamp(1, 0xff_ffff);
        at += micros as f64 / 1e6 * long;
        let [_, a, b, c] = micros.to_be_bytes();
        score.push((pair[0].0, 1, vec![0xff, 0x51, 3, a, b, c]));
    }
    let mut out = b"MThd".to_vec();
    out.extend([0, 0, 0, 6, 0, 1, 0, 3]);
    out.extend((BEAT as u16).to_be_bytes());
    out.extend(track(score));
    for (left, name) in [(false, "Right hand"), (true, "Left hand")] {
        let channel = left as u8;
        let mut events = vec![(0, 0, named(3, name)), (0, 0, vec![0xc0 | channel, 0])];
        for ((n, on), _) in heard.notes.iter().zip(&page.begin).zip(&page.left).filter(|(_, l)| **l == left) {
            let on = *on;
            events.push((on, 3, vec![0x90 | channel, n.pitch, n.loud]));
            events.push((tick(n.off).max(on + 1), 1, vec![0x80 | channel, n.pitch, 64]));
        }
        // the pedals hold what both hands play
        for (pedal, spans) in [(64, &heard.sustain), (67, &heard.soft)] {
            for (down, up) in spans {
                let on = tick(*down);
                events.push((on, 2, vec![0xb0 | channel, pedal, 127]));
                events.push((tick(*up).max(on + 1), 0, vec![0xb0 | channel, pedal, 0]));
            }
        }
        out.extend(track(events));
    }
    out
}
