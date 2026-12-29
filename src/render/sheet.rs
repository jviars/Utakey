//! The sheet music strip: engraved with the Bravura music font (SMuFL).
//!
//! Every source track gets its own staff — the bundled Canon in D shows the
//! three violins over the cello like a miniature score, while a two-hand piano
//! arrangement naturally falls out as a grand staff. Notes are coloured by the
//! hand that plays them once their moment has passed, the page turns a bar
//! early, and clicking the strip jumps playback.
//!
//! Geometry is in staff spaces (sp): a SMuFL em square is exactly 4 staff
//! spaces. Glyph origins: noteheads and accidentals are vertically centered on
//! their staff position, the G clef's origin is the G line, the F clef's the F
//! line, flags hang from the stem tip.

use macroquad::prelude::*;
use std::collections::BTreeMap;

use crate::registry::ColorPair;
use crate::render::piano::hand_color;
use crate::render::sheet_model::{Dur, EngNote, Engraving};

const G_CLEF: char = '\u{E050}';
const F_CLEF: char = '\u{E062}';
const HEAD_WHOLE: char = '\u{E0A2}';
const HEAD_HALF: char = '\u{E0A3}';
const HEAD_BLACK: char = '\u{E0A4}';
const ACC_SHARP: char = '\u{E262}';
const ACC_FLAT: char = '\u{E260}';
const FLAG8_UP: char = '\u{E240}';
const FLAG8_DOWN: char = '\u{E241}';
const FLAG16_UP: char = '\u{E242}';
const FLAG16_DOWN: char = '\u{E243}';
const TIMESIG_ZERO: u32 = 0xE080;

// key signature step tables, treble then bass, sharps then flats
const TREBLE_SHARP_STEPS: [i32; 7] = [38, 35, 32, 36, 33, 37, 34];
const BASS_SHARP_STEPS: [i32; 7] = [24, 21, 25, 22, 19, 23, 20];
const TREBLE_FLAT_STEPS: [i32; 7] = [34, 37, 33, 36, 32, 35, 31];
const BASS_FLAT_STEPS: [i32; 7] = [20, 23, 19, 22, 18, 21, 24];

#[derive(Clone, Copy, PartialEq)]
pub enum Clef {
    Treble,
    Bass,
}

impl Clef {
    /// staff position in spaces above the bottom line for a diatonic step
    fn pos(self, step: i32) -> f32 {
        match self {
            Clef::Treble => (step - 30) as f32 / 2.0,
            Clef::Bass => (step - 18) as f32 / 2.0,
        }
    }
    fn sharp_table(self) -> &'static [i32; 7] {
        match self {
            Clef::Treble => &TREBLE_SHARP_STEPS,
            Clef::Bass => &BASS_SHARP_STEPS,
        }
    }
    fn flat_table(self) -> &'static [i32; 7] {
        match self {
            Clef::Treble => &TREBLE_FLAT_STEPS,
            Clef::Bass => &BASS_FLAT_STEPS,
        }
    }
    #[allow(dead_code)]
    fn bottom_step(self) -> i32 {
        match self {
            Clef::Treble => 30,
            Clef::Bass => 18,
        }
    }
}

pub struct SheetRenderer {
    pub font: Font,
    pub eng: Engraving,
    pub clefs: Vec<Clef>,
    pub window_start: usize,
    pub window_anim: f32,
    pub flipping_from: Option<usize>,
}

#[derive(Clone, Copy)]
pub struct SheetLayout {
    pub strip_h: f32,
    pub sp: f32,
    pub staff_count: usize,
    pub stride: f32,
    pub first_bottom: f32,
    pub measures_x: f32,
    pub measures_w: f32,
    pub measures_per_page: usize,
}

impl SheetLayout {
    pub fn new(sw: f32, sh: f32, enabled: bool, staff_count: usize) -> SheetLayout {
        let count = staff_count.max(1);
        let strip_h = if enabled {
            let base = sh * if count > 2 { 0.34 } else { 0.24 };
            base.clamp(170.0, 330.0)
        } else {
            0.0
        };
        // stride: distance between neighbouring staff bottom lines
        // budget: count staves of 4sp each plus breathing room for ledger lines
        let sp = (strip_h / (count as f32 * 9.4 + 4.0)).clamp(5.0, 11.5);
        let stride = sp * 9.4;
        let span = (count - 1) as f32 * stride;
        let first_bottom = strip_h * 0.52 - span / 2.0;
        let measures_x = sw * 0.055 + sp * 9.5;
        let measures_w = sw - measures_x - sw * 0.03;
        let measures_per_page = if sw > 1300.0 { 3 } else { 2 };
        SheetLayout { strip_h, sp, staff_count: count, stride, first_bottom, measures_x, measures_w, measures_per_page }
    }

    pub fn staff_bottom(&self, staff: usize) -> f32 {
        self.first_bottom + staff as f32 * self.stride
    }
}

/// one chord or single note at one onset on one staff
struct Chord<'a> {
    notes: Vec<&'a EngNote>,
    pos: f32,
    x: f32,
    dur: Dur,
}

impl SheetRenderer {
    pub fn new(font: Font, eng: Engraving) -> Self {
        let clefs = eng
            .staff_mean_pitch
            .iter()
            .map(|mean| if *mean >= 57.0 { Clef::Treble } else { Clef::Bass })
            .collect();
        SheetRenderer { font, eng, clefs, window_start: 0, window_anim: 0.0, flipping_from: None }
    }

    /// keep the window on the playing measure, turning the page one bar early
    pub fn follow(&mut self, t: f32, layout: &SheetLayout) {
        let m = self.eng.measure_at(t);
        let next = window_for_measure(self.window_start, m, layout.measures_per_page);
        if next != self.window_start {
            self.flipping_from = Some(self.window_start);
            self.window_start = next;
            self.window_anim = 0.0;
        }
    }

    fn glyph(&self, ch: char, x: f32, y: f32, size: u16, color: Color) {
        draw_text_ex(
            &ch.to_string(),
            x,
            y,
            TextParams { font: Some(&self.font), font_size: size, color, ..Default::default() },
        );
    }

    fn sy(bottom: f32, pos: f32, sp: f32) -> f32 {
        bottom - pos * sp
    }

    pub fn draw(&mut self, layout: &SheetLayout, t: f32, sw: f32, pair: &ColorPair, ink: Color, dt: f32) {
        let sp = layout.sp;
        let font_px = (sp * 4.0).round() as u16;
        self.window_anim = (self.window_anim + dt * 3.2).min(1.0);

        // backing band: dark at the top, dissolving downwards
        let steps = 12;
        for s in 0..steps {
            let tt = s as f32 / steps as f32;
            let a = 0.70 + (0.12 - 0.70) * tt;
            draw_rectangle(0.0, layout.strip_h * tt, sw, layout.strip_h / steps as f32 + 0.5, Color::new(0.015, 0.02, 0.02, a));
        }

        let page_alpha = if self.flipping_from.is_some() { 0.35 + 0.65 * self.window_anim } else { 1.0 };
        let ink = Color::new(ink.r, ink.g, ink.b, ink.a * page_alpha);

        let mpp = layout.measures_per_page;
        let first = self.window_start;
        let last = first + mpp;
        let measure_w = layout.measures_w / mpp as f32;

        let line_c = Color::new(ink.r, ink.g, ink.b, 0.42 * ink.a);
        let staff_line = (sp * 0.13).max(1.0);
        let left = layout.measures_x - sp * 1.2;
        let right = layout.measures_x + layout.measures_w;
        let clef_x = sw * 0.055 * 0.35 + sp * 0.7;

        // staves, clefs, key and time signatures
        for staff in 0..layout.staff_count.min(self.clefs.len()) {
            let bottom = layout.staff_bottom(staff);
            let clef = self.clefs[staff];
            for l in 0..5 {
                let y = bottom - l as f32 * sp;
                draw_rectangle(left, y - staff_line / 2.0, right - left, staff_line, line_c);
            }
            match clef {
                Clef::Treble => self.glyph(G_CLEF, clef_x, Self::sy(bottom, 1.0, sp), font_px, ink),
                Clef::Bass => self.glyph(F_CLEF, clef_x, Self::sy(bottom, 3.0, sp), font_px, ink),
            }

            // key signature
            let ks = self.eng.key_sig;
            let mut kx = clef_x + sp * 3.3;
            let (table, acc) = if ks > 0 { (clef.sharp_table(), ACC_SHARP) } else { (clef.flat_table(), ACC_FLAT) };
            for i in 0..(ks.unsigned_abs() as usize).min(7) {
                let pos = clef.pos(table[i]);
                self.glyph(acc, kx, Self::sy(bottom, pos, sp), font_px, ink);
                kx += sp * 1.3;
            }
            if ks == 0 {
                kx = clef_x + sp * 3.3;
            }

            // time signature
            let (beats, unit_power) = self.eng.time_sig;
            let denom = 2u32.pow(unit_power as u32);
            let tsx = kx + sp * 1.0;
            self.draw_digits(beats as u32, tsx, Self::sy(bottom, 3.0, sp), font_px, ink);
            self.draw_digits(denom, tsx, Self::sy(bottom, 1.0, sp), font_px, ink);
        }

        // barlines span the whole system
        let top_y = layout.staff_bottom(0) - 4.0 * sp;
        let bot_y = layout.staff_bottom(layout.staff_count.min(self.clefs.len()) - 1);
        draw_rectangle(left - 0.5, top_y, 1.0, bot_y - top_y, line_c);
        for m in (first + 1)..last {
            let x = layout.measures_x + (m - first) as f32 * measure_w;
            draw_rectangle(x - 0.5, top_y, 1.0, bot_y - top_y, line_c);
        }

        // per-measure spacing maps: notation-style horizontal allocation.
        // every onset gets room proportional to its time gap but never less
        // than a minimum, so dense passages stretch open
        let mut spacing: BTreeMap<usize, Vec<(f32, f32)>> = BTreeMap::new();
        for m in first..last {
            let mut onsets: Vec<f32> = self
                .eng
                .notes
                .iter()
                .filter(|n| n.measure == m)
                .map(|n| n.pos)
                .collect();
            onsets.sort_by(|a, b| a.partial_cmp(b).unwrap());
            onsets.dedup_by(|a, b| (*a - *b).abs() < 0.0005);
            spacing.insert(m, build_spacing(&onsets, measure_w, sp));
        }

        // group visible notes into chords per staff and onset
        let mut groups: BTreeMap<(usize, i64), Vec<&EngNote>> = BTreeMap::new();
        for n in &self.eng.notes {
            if n.measure < first || n.measure >= last {
                continue;
            }
            let onset = (n.measure as i64) * 4096 + (n.pos * 4096.0).round() as i64;
            groups.entry((n.staff, onset)).or_default().push(n);
        }

        let mut per_staff: BTreeMap<usize, Vec<Chord>> = BTreeMap::new();
        for ((staff, _onset), group) in &groups {
            let first_note = group[0];
            let frac = spacing
                .get(&first_note.measure)
                .and_then(|map| map_spacing(map, first_note.pos))
                .unwrap_or(first_note.pos);
            let measure_w_inner = measure_w * 0.94;
            let x = layout.measures_x
                + (first_note.measure - first) as f32 * measure_w
                + frac * measure_w_inner
                + measure_w * 0.03;
            let dur = group.iter().map(|n| n.dur).min_by_key(|d| *d as u8).unwrap_or(Dur::Quarter);
            per_staff.entry(*staff).or_default().push(Chord { notes: group.clone(), pos: first_note.pos, x, dur });
        }

        for (staff, mut chords) in per_staff {
            chords.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
            let clef = self.clefs.get(staff).copied().unwrap_or(Clef::Treble);
            self.draw_staff_voice(&mut chords, staff, clef, layout, t, pair, ink, font_px);
        }
    }

    fn draw_digits(&self, n: u32, x: f32, y: f32, font_px: u16, color: Color) {
        for (i, d) in n.to_string().chars().enumerate() {
            if let Some(digit) = d.to_digit(10) {
                let ch = char::from_u32(TIMESIG_ZERO + digit).unwrap();
                self.glyph(ch, x + i as f32 * font_px as f32 * 0.30, y, font_px, color);
            }
        }
    }

    /// draw one staff's chords, beaming consecutive short notes per beat
    #[allow(clippy::too_many_arguments)]
    fn draw_staff_voice(&self, chords: &mut [Chord], staff: usize, clef: Clef, layout: &SheetLayout, t: f32, pair: &ColorPair, ink: Color, font_px: u16) {
        // figure out beam groups: runs of flagged chords inside one beat
        let mut beam_id = vec![-1i32; chords.len()];
        let mut next_beam = 0i32;
        let mut i = 0;
        while i < chords.len() {
            if !chords[i].dur.flagged() {
                i += 1;
                continue;
            }
            let measure = chords[i].notes[0].measure;
            let beat = (chords[i].pos * 4.0).floor() as i32;
            let mut j = i;
            let mut count = 0;
            while j < chords.len()
                && chords[j].notes[0].measure == measure
                && (chords[j].pos * 4.0).floor() as i32 == beat
                && chords[j].dur.flagged()
            {
                count += 1;
                j += 1;
            }
            if count >= 2 {
                for k in i..j {
                    beam_id[k] = next_beam;
                }
                next_beam += 1;
            }
            i = j.max(i + 1);
        }

        for (idx, chord) in chords.iter().enumerate() {
            self.draw_chord(chord, staff, clef, layout, t, pair, ink, font_px, beam_id[idx] >= 0);
        }

        // beams over each group
        let mut idx = 0;
        while idx < chords.len() {
            if beam_id[idx] < 0 {
                idx += 1;
                continue;
            }
            let id = beam_id[idx];
            let mut group = Vec::new();
            while idx < chords.len() && beam_id[idx] == id {
                group.push(&chords[idx]);
                idx += 1;
            }
            self.draw_beam(&group, staff, clef, layout, t, pair, ink);
        }
    }

    /// played notes wear the hand colour, sounding notes burn a little brighter
    fn note_color(&self, chord: &Chord, t: f32, pair: &ColorPair, ink: Color) -> Color {
        let first = chord.notes[0];
        let played = t >= first.t - 0.02;
        let sounding = t >= first.t && t < first.end_t;
        if played {
            let rgb = hand_color(pair, first.hand);
            let lift = if sounding { 1.3 } else { 1.0 };
            Color::new((rgb[0] * lift).min(1.0), (rgb[1] * lift).min(1.0), (rgb[2] * lift).min(1.0), 0.95 * ink.a)
        } else {
            Color::new(ink.r, ink.g, ink.b, 0.82 * ink.a)
        }
    }

    fn stem_dir(&self, chord: &Chord, clef: Clef) -> (bool, f32, f32) {
        let positions: Vec<f32> = chord.notes.iter().map(|n| clef.pos(n.step)).collect();
        let mean = positions.iter().sum::<f32>() / positions.len() as f32;
        let stem_up = mean < 2.2;
        let attach = if stem_up {
            positions.iter().cloned().fold(f32::MIN, f32::max)
        } else {
            positions.iter().cloned().fold(f32::MAX, f32::min)
        };
        (stem_up, attach, mean)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_chord(&self, chord: &Chord, staff: usize, clef: Clef, layout: &SheetLayout, t: f32, pair: &ColorPair, ink: Color, font_px: u16, in_beam: bool) {
        let sp = layout.sp;
        let bottom = layout.staff_bottom(staff);
        let color = self.note_color(chord, t, pair, ink);
        let x = chord.x;

        let dur = chord.dur;
        let hollow = dur.hollow();
        let head = if dur == Dur::Whole {
            HEAD_WHOLE
        } else if hollow {
            HEAD_HALF
        } else {
            HEAD_BLACK
        };
        let has_stem = dur != Dur::Whole;
        let head_w = 1.18 * sp;

        let positions: Vec<f32> = chord.notes.iter().map(|n| clef.pos(n.step)).collect();
        let (stem_up, attach_pos, _) = self.stem_dir(chord, clef);
        let stem_x = if stem_up { x + head_w - sp * 0.06 } else { x + sp * 0.06 };

        // accidentals
        for (i, n) in chord.notes.iter().enumerate() {
            if n.alter != 0 {
                let y = Self::sy(bottom, positions[i], sp);
                let acc = if n.alter > 0 { ACC_SHARP } else { ACC_FLAT };
                let stagger = if chord.notes.len() > 1 && i % 2 == 1 { sp * 0.9 } else { 0.0 };
                self.glyph(acc, x - sp * 1.55 - stagger, y, font_px, color);
            }
        }

        // noteheads and ledger lines
        for (i, n) in chord.notes.iter().enumerate() {
            let pos = positions[i];
            let y = Self::sy(bottom, pos, sp);
            let second_offset = chord.notes.iter().enumerate().any(|(j, m)| j != i && (n.step - m.step).abs() == 1 && n.step < m.step);
            let ox = if second_offset {
                if stem_up { -head_w * 0.98 } else { head_w * 0.98 }
            } else {
                0.0
            };
            self.glyph(head, x + ox, y, font_px, color);

            // ledger lines wherever the notehead reaches past the staff
            let lw = (sp * 0.16).max(1.0);
            for p in ledger_positions(pos) {
                let ly = Self::sy(bottom, p, sp);
                draw_rectangle(x + ox - sp * 0.35, ly - lw / 2.0, head_w + sp * 0.7, lw, color);
            }
        }

        // stem, unless beamed (the beam pass draws the stems then)
        if has_stem && !in_beam {
            let base_y = Self::sy(bottom, attach_pos, sp);
            let tip_pos = if stem_up { attach_pos + 3.4 } else { attach_pos - 3.4 };
            let tip_y = Self::sy(bottom, tip_pos, sp);
            let stem_w = (sp * 0.12).max(1.0);
            draw_rectangle(stem_x - stem_w / 2.0, tip_y.min(base_y), stem_w, (base_y - tip_y).abs() + stem_w, color);

            if dur.flagged() {
                let flag = match (stem_up, dur) {
                    (true, Dur::Eighth) => FLAG8_UP,
                    (true, _) => FLAG16_UP,
                    (false, Dur::Eighth) => FLAG8_DOWN,
                    (false, _) => FLAG16_DOWN,
                };
                self.glyph(flag, stem_x - sp * 0.06, tip_y, font_px, color);
            }
        }

        // augmentation dot
        if chord.notes.iter().any(|n| n.dotted) {
            let pos = positions[0];
            let on_line = (pos * 2.0).round() as i32 % 2 == 0;
            let dot_pos = if on_line { pos + 0.5 } else { pos };
            let dot_y = Self::sy(bottom, dot_pos, sp);
            draw_circle(x + head_w + sp * 0.85, dot_y, sp * 0.2, color);
        }
    }

    /// a beam across a run of short notes: one thick bar the stems all reach
    fn draw_beam(&self, group: &[&Chord], staff: usize, clef: Clef, layout: &SheetLayout, t: f32, pair: &ColorPair, ink: Color) {
        if group.len() < 2 {
            return;
        }
        let sp = layout.sp;
        let bottom = layout.staff_bottom(staff);

        let geom: Vec<(bool, f32, f32)> = group.iter().map(|c| self.stem_dir(c, clef)).collect();
        let stem_up = geom[0].0;
        let head_w = 1.18 * sp;
        let xs: Vec<f32> = group
            .iter()
            .map(|c| if stem_up { c.x + head_w - sp * 0.06 } else { c.x + sp * 0.06 })
            .collect();

        // beam height: a stem's length beyond the notehead closest to the beam,
        // never crossing a notehead in the group
        let extreme = if stem_up {
            geom.iter().map(|g| g.1).fold(f32::MIN, f32::max)
        } else {
            geom.iter().map(|g| g.1).fold(f32::MAX, f32::min)
        };
        let beam_pos = if stem_up { extreme + 3.1 } else { extreme - 3.1 };
        // keep beams inside the strip so nothing clips at the edges
        let beam_y_raw = Self::sy(bottom, beam_pos, sp);
        let beam_y = beam_y_raw.clamp(3.0, layout.strip_h - 4.0);
        let beam_pos_eff = (bottom - beam_y) / sp;

        let beam_h = (sp * 0.5).max(2.0);
        let x0 = *xs.first().unwrap();
        let x1 = *xs.last().unwrap();
        let stem_w = (sp * 0.12).max(1.0);

        for (c, (g, sx)) in group.iter().zip(geom.iter().zip(&xs)) {
            let ccolor = self.note_color(c, t, pair, ink);
            let base_y = Self::sy(bottom, g.1, sp);
            let top = beam_y.min(base_y);
            draw_rectangle(sx - stem_w / 2.0, top, stem_w, (base_y - beam_y).abs() + stem_w, ccolor);
        }

        // the beam is drawn in segments so the played/unplayed colour
        // boundary can fall mid-beam, right where the music is
        let y0 = beam_y - beam_h / 2.0;
        let any16 = group.iter().any(|c| c.dur == Dur::Sixteenth);
        let offset = beam_h + sp * 0.35;
        let y1 = if stem_up { y0 + offset } else { y0 - offset };
        for i in 0..group.len() {
            let seg_color = self.note_color(group[i], t, pair, ink);
            let seg_x0 = xs[i] - stem_w / 2.0;
            let seg_x1 = if i + 1 < group.len() { xs[i + 1] + stem_w / 2.0 } else { xs[i] + stem_w / 2.0 };
            draw_rectangle(seg_x0, y0, seg_x1 - seg_x0, beam_h, seg_color);
            if any16 {
                draw_rectangle(seg_x0, y1, seg_x1 - seg_x0, beam_h, seg_color);
            }
        }
        let _ = (x0, x1);
        let _ = beam_pos_eff;
    }

    /// a click in the strip: which moment does it point at?
    pub fn time_at(&self, layout: &SheetLayout, x: f32) -> Option<f32> {
        time_at_click(&self.eng, self.window_start, layout, x)
    }
}

/// which window start should be showing while `measure` plays, given the
/// page turns one bar before the playing measure would fall off the end
pub fn window_for_measure(current: usize, measure: usize, measures_per_page: usize) -> usize {
    if measure < current || (measure >= current + measures_per_page - 1 && measure != current) {
        measure
    } else {
        current
    }
}

/// where in time a click in the strip points
pub fn time_at_click(eng: &Engraving, window_start: usize, layout: &SheetLayout, x: f32) -> Option<f32> {
    if x < layout.measures_x || x > layout.measures_x + layout.measures_w {
        return None;
    }
    let mpp = layout.measures_per_page;
    let measure_w = layout.measures_w / mpp as f32;
    let rel = x - layout.measures_x;
    let measure = window_start + (rel / measure_w) as usize;
    let frac = (rel % measure_w) / measure_w;
    Some(eng.time_in_measure(measure, frac / 0.94))
}

/// which ledger-line positions a notehead at `pos` needs, in staff spaces.
/// lines continue their integer rhythm past the staff: a head centred on a
/// line gets the line through it, a head in a space gets the line beside it
pub fn ledger_positions(pos: f32) -> Vec<f32> {
    let mut out = Vec::new();
    // staff lines sit at integer positions 0..=4; the rhythm continues past
    // the staff, and every integer line out to the note is drawn
    let mut p = -1.0f32;
    while p >= pos - 0.01 {
        out.push(p);
        p -= 1.0;
    }
    let mut p = 5.0f32;
    while p <= pos + 0.01 {
        out.push(p);
        p += 1.0;
    }
    out
}

/// time positions -> horizontal fraction within the measure, engraving style:
/// gaps proportional to time but with a floor so dense writing stays readable
fn build_spacing(onsets: &[f32], measure_w: f32, sp: f32) -> Vec<(f32, f32)> {
    if onsets.is_empty() {
        return vec![(0.0, 0.0), (1.0, 1.0)];
    }
    let inner = measure_w * 0.94;
    let min_gap_px = sp * 3.0;
    let mut px: Vec<f32> = Vec::with_capacity(onsets.len());
    let mut prev = 0.0f32;
    for (i, o) in onsets.iter().enumerate() {
        let time_px = o * inner;
        let v = if i == 0 { time_px.max(0.0) } else { time_px.max(prev + min_gap_px) };
        px.push(v);
        prev = v;
    }
    let tail = min_gap_px * 1.6;
    let end_px = *px.last().unwrap() + tail;
    let scale = if end_px > inner { inner / end_px } else { 1.0 };
    onsets.iter().zip(&px).map(|(o, p)| (*o, p * scale / inner)).collect()
}

/// look up the horizontal fraction for a time position inside a measure
fn map_spacing(map: &[(f32, f32)], pos: f32) -> Option<f32> {
    if map.is_empty() {
        return Some(pos);
    }
    for (t, f) in map {
        if (t - pos).abs() < 0.0005 {
            return Some(*f);
        }
    }
    for w in map.windows(2) {
        let (t0, f0) = w[0];
        let (t1, f1) = w[1];
        if pos >= t0 && pos <= t1 {
            let u = if (t1 - t0).abs() < 1e-6 { 0.0 } else { (pos - t0) / (t1 - t0) };
            return Some(f0 + (f1 - f0) * u);
        }
    }
    if pos < map[0].0 {
        return Some(map[0].1 * pos / map[0].0.max(1e-6));
    }
    let (lt, lf) = *map.last().unwrap();
    if pos >= lt {
        let span = (1.0 - lt).max(1e-6);
        return Some((lf + (pos - lt) / span * (1.0 - lf)).min(1.0));
    }
    Some(pos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::{read_midi, MidiOptions};
    use crate::render::sheet_model::engrave;

    fn canon() -> Engraving {
        let data = include_bytes!("../../assets/canon-mids/canon_per_3_violini_e_basso.mid");
        let score = read_midi(data, &MidiOptions::default()).unwrap();
        engrave(&score)
    }

    fn layout() -> SheetLayout {
        SheetLayout { strip_h: 200.0, sp: 8.0, staff_count: 4, stride: 70.0, first_bottom: 60.0, measures_x: 100.0, measures_w: 1200.0, measures_per_page: 3 }
    }

    #[test]
    fn page_turns_one_bar_early() {
        let eng = canon();
        let mpp = 3;

        // playing measure 0 or 1: the first page still covers what comes next
        assert_eq!(window_for_measure(0, 0, mpp), 0);
        assert_eq!(window_for_measure(0, 1, mpp), 0);

        // measure 2 is the last visible bar — the turn happens as it begins,
        // so the player never reads the final bar of a page when it starts
        assert_eq!(window_for_measure(0, 2, mpp), 2);
        // afterwards the window follows measure by measure
        assert_eq!(window_for_measure(2, 2, mpp), 2);
        assert_eq!(window_for_measure(2, 3, mpp), 2);
        assert_eq!(window_for_measure(2, 4, mpp), 4);
        // seeking back returns the window
        assert_eq!(window_for_measure(4, 0, mpp), 0);
    }

    #[test]
    fn click_maps_to_measure_time() {
        let eng = canon();
        let layout = layout();
        let measure_w = 1200.0 / 3.0;

        let x = 100.0 + measure_w * 0.5;
        let t = time_at_click(&eng, 0, &layout, x).unwrap();
        let expect = eng.time_in_measure(0, 0.5 / 0.94);
        assert!((t - expect).abs() < 0.05, "got {t}, want {expect}");

        let x = 100.0 + measure_w * 2.5;
        let t = time_at_click(&eng, 0, &layout, x).unwrap();
        let m2 = eng.time_in_measure(2, 0.5 / 0.94);
        assert!((t - m2).abs() < 0.05);

        assert!(time_at_click(&eng, 0, &layout, 10.0).is_none());
    }

    #[test]
    fn ledger_lines_follow_the_line_rhythm() {
        // middle C under the treble staff: pos -1, one ledger through the head
        assert_eq!(ledger_positions(-1.0), vec![-1.0]);
        // the space just under that: the same ledger rests on the head
        assert_eq!(ledger_positions(-1.5), vec![-1.0]);
        // a line lower still: two ledgers
        assert_eq!(ledger_positions(-2.0), vec![-1.0, -2.0]);
        // just below the bottom line, in the space: nothing
        assert!(ledger_positions(-0.5).is_empty());
        assert!(ledger_positions(0.0).is_empty());
        // above the staff: first ledger at 5, and only for notes reaching it
        assert_eq!(ledger_positions(5.0), vec![5.0]);
        assert!(ledger_positions(4.5).is_empty(), "the space just above the staff needs nothing");
        assert_eq!(ledger_positions(5.5), vec![5.0], "the space beyond the first ledger");
        assert!(ledger_positions(4.0).is_empty());
        // high violin territory: several ledgers
        assert_eq!(ledger_positions(7.0), vec![5.0, 6.0, 7.0]);
    }

    #[test]
    fn canon_has_four_staves() {
        let eng = canon();
        assert_eq!(eng.staff_mean_pitch.len(), 4, "three violins and a cello");
        assert!(eng.staff_mean_pitch[0] > eng.staff_mean_pitch[3], "highest first");
    }
}
