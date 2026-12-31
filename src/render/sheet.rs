//! The sheet music strip: engraved with the Bravura music font (SMuFL).
//!
//! Every source track gets its own staff — the bundled Canon in D shows the
//! three violins over the cello like a miniature score, while a two-hand piano
//! arrangement naturally falls out as a grand staff. It is black on white like
//! any page of music, with a band of lime over the moment that sounds. The page
//! turns a bar early, and clicking jumps.
//!
//! Heights on a staff are counted in spaces from its bottom line, and a SMuFL
//! em is exactly four of those spaces.

use macroquad::prelude::*;

use crate::midi::Hand;
use crate::render::gfx::{alpha, clip_to, disc, fill, pixels_per_point, quad};
use crate::render::palette::SOFT;
use crate::render::sheet_model::{Dur, EngNote, Engraving};
use crate::render::words::{glyph, letters_last, Fonts, Weight};
use crate::render::theme::theme;

const BRACE: char = '\u{E000}';
const G_CLEF: char = '\u{E050}';
const F_CLEF: char = '\u{E062}';
const TIME_DIGITS: u32 = 0xE080;
const HEAD_W: f32 = 1.18;

/// the sign for an alteration
fn accidental(alter: i32) -> char {
    match alter {
        ..=-2 => '\u{E264}',
        -1 => '\u{E260}',
        0 => '\u{E261}',
        1 => '\u{E262}',
        2.. => '\u{E263}',
    }
}

fn head(dur: Dur) -> char {
    match dur {
        Dur::Whole => '\u{E0A2}',
        Dur::Half => '\u{E0A3}',
        _ => '\u{E0A4}',
    }
}

fn flag(dur: Dur, up: bool) -> char {
    match (dur, up) {
        (Dur::Sixteenth, true) => '\u{E242}',
        (Dur::Sixteenth, false) => '\u{E243}',
        (_, true) => '\u{E240}',
        (_, false) => '\u{E241}',
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Clef {
    Treble,
    Bass,
}

impl Clef {
    /// the step on the bottom line
    fn foot(self) -> i32 {
        match self {
            Clef::Treble => 30, // E4
            Clef::Bass => 18,   // G2
        }
    }

    fn height(self, step: i32) -> f32 {
        (step - self.foot()) as f32 / 2.0
    }

    /// Where the signs of a key signature go, in the order they are written.
    fn signature(self, key_sig: i8) -> impl Iterator<Item = f32> {
        // F C G D A E B on a treble staff; B E A D G C F for flats
        const SHARPS: [i32; 7] = [38, 35, 39, 36, 33, 37, 34];
        const FLATS: [i32; 7] = [34, 37, 33, 36, 32, 35, 31];
        let steps = if key_sig > 0 { SHARPS } else { FLATS };
        // the same shape sits two letters, less two octaves, lower in the bass
        let lower = if self == Clef::Bass { 14 } else { 0 };
        steps.into_iter().take(key_sig.unsigned_abs() as usize).map(move |step| self.height(step - lower))
    }
}

/// Where the strip and everything on it sits.
#[derive(Clone)]
pub struct SheetLayout {
    pub area: Rect,
    /// one staff space
    sp: f32,
    /// from one staff to the next
    stride: f32,
    first_foot: f32,
    staves: usize,
    pub lane: Rect,
    pub bars_shown: usize,
    bar_w: f32,
}

impl SheetLayout {
    /// a piano score has air between its staves; a bigger ensemble is closer set
    fn apart(staves: usize) -> f32 {
        if staves > 2 { 8.4 } else { 10.2 }
    }

    /// how tall the music is, counted in the space between two lines
    pub fn spaces(eng: &Engraving) -> f32 {
        let staves = eng.staff_mean_pitch.len().max(1);
        5.4 + (staves - 1) as f32 * Self::apart(staves) + 9.0
    }

    pub fn new(top: f32, sw: f32, sh: f32, eng: &Engraving) -> SheetLayout {
        let spaces = Self::spaces(eng);
        // whole pixels between lines, so all five look the same
        let dpi = pixels_per_point();
        let sp = (sh * 0.0079).min(sh * 0.27 / spaces).clamp(4.0, 11.0);
        let sp = (sp * dpi).round() / dpi;
        let margin = (sw * 0.0334).clamp(20.0, 48.0);
        Self::fit(Rect::new(margin, top, sw - margin * 2.0, (spaces * sp).round()), sp, 40.0, eng)
    }

    /// The music within a box, `sp` from line to line. A bar is `bar` of those
    /// wide, or a little more or less to fill the box
    pub fn fit(area: Rect, sp: f32, bar: f32, eng: &Engraving) -> SheetLayout {
        let staves = eng.staff_mean_pitch.len().max(1);
        let apart = Self::apart(staves);
        let top = area.y;
        let (beats, _) = eng.time_sig;
        let signs = eng.key_sig.unsigned_abs() as f32 * 1.05;
        let front = sp * (1.0 + 2.7 + 0.9 + signs + 0.5 + if beats > 9 { 3.2 } else { 1.8 } + 0.8);
        let lane = Rect::new(area.x + front, top, area.w - front, area.h);
        let bars_shown = ((lane.w / (sp * bar)) as usize).clamp(1, eng.bars.max(1));
        SheetLayout {
            area,
            sp,
            stride: (apart * sp).round(),
            first_foot: (top + 5.4 * sp).round() + 4.0 * sp,
            staves,
            lane,
            bars_shown,
            bar_w: lane.w / bars_shown as f32,
        }
    }

    /// While the page grows narrower or wider, its bars go from one width to
    /// another too, and those at its end are cut off. A whole number of them
    /// would jump.
    pub fn between(mut self, from: &SheetLayout, to: &SheetLayout, along: f32) -> SheetLayout {
        self.bar_w = from.bar_w + (to.bar_w - from.bar_w) * along;
        self.bars_shown = (self.lane.w / self.bar_w).ceil().max(1.0) as usize;
        self
    }

    /// the same page, `by` higher up
    pub fn raised(mut self, by: f32) -> SheetLayout {
        self.area.y -= by;
        self.lane.y -= by;
        self.first_foot -= by;
        self
    }

    fn foot(&self, staff: usize) -> f32 {
        self.first_foot + staff as f32 * self.stride
    }

    fn y(&self, staff: usize, height: f32) -> f32 {
        self.foot(staff) - height * self.sp
    }
}

/// Where the moments of one bar sit across it. Playing time and the page run
/// at different paces, and this turns one into the other, both ways.
struct Spacing(Vec<(f32, f32)>);

impl Spacing {
    /// `moments` are the places in the bar where notes begin, in order, and
    /// whether any of them needs room for a sign; `extra` is what else stands
    /// in front of them
    fn new(moments: &[(f32, bool)], bar_w: f32, sp: f32, extra: f32) -> Self {
        let (front, tail) = ((2.2 + extra) * sp, 1.6 * sp);
        let even = |pos: f32| front + pos * (bar_w - front - tail * 0.5);
        let mut at: Vec<(f32, f32)> = Vec::with_capacity(moments.len() + 2);
        for &(pos, signed) in moments {
            let room = if signed { 2.8 } else { 1.7 } * sp;
            let x = at.last().map_or(even(pos), |(_, x)| even(pos).max(x + room));
            at.push((pos, x));
        }
        // too much for the bar: close everything up alike
        let last = at.last().map_or(front, |p| p.1);
        if last > bar_w - tail {
            let squeeze = (bar_w - tail - front) / (last - front);
            at.iter_mut().for_each(|p| p.1 = front + (p.1 - front) * squeeze);
        }
        if at.first().is_none_or(|p| p.0 > 0.001) {
            at.insert(0, (0.0, front));
        }
        // the end of this bar is the first note of the next
        at.push((1.0, bar_w + front));
        Spacing(at)
    }

    fn along(&self, from: f32, key: impl Fn(&(f32, f32)) -> (f32, f32)) -> f32 {
        let after = self.0.partition_point(|p| key(p).0 <= from).clamp(1, self.0.len() - 1);
        let ((a, x), (b, y)) = (key(&self.0[after - 1]), key(&self.0[after]));
        x + (y - x) * ((from - a) / (b - a).max(0.0001)).clamp(0.0, 1.0)
    }

    fn x(&self, pos: f32) -> f32 {
        self.along(pos, |p| *p)
    }

    fn pos(&self, x: f32) -> f32 {
        self.along(x, |p| (p.1, p.0))
    }
}

/// everything one staff plays at one moment
struct Chord<'a> {
    x: f32,
    pos: f32,
    /// from the lowest up
    notes: Vec<&'a EngNote>,
    low: f32,
    high: f32,
    dur: Dur,
}

pub struct SheetRenderer {
    pub eng: Engraving,
    clefs: Vec<Clef>,
    /// indices into `eng.notes` where each bar begins
    bar_starts: Vec<usize>,
    /// the first bar on the page
    first: usize,
    /// where the page has slid to on its way there
    view: f32,
}

impl SheetRenderer {
    pub fn new(eng: Engraving) -> Self {
        let clefs = eng.bass.iter().map(|bass| if *bass { Clef::Bass } else { Clef::Treble }).collect();
        let bar_starts = (0..=eng.bars).map(|bar| eng.notes.partition_point(|n| n.measure < bar)).collect();
        SheetRenderer { eng, clefs, bar_starts, first: 0, view: 0.0 }
    }

    fn bar_notes(&self, bar: usize) -> &[EngNote] {
        &self.eng.notes[self.bar_starts[bar]..self.bar_starts[bar + 1]]
    }

    /// is its time signature written in front of a bar? That of the first bar
    /// in view stands at the front of the page
    fn says_metre(&self, bar: usize) -> bool {
        self.eng.new_metre(bar) && bar != self.view.round() as usize
    }

    fn spacing(&self, bar: usize, layout: &SheetLayout) -> Spacing {
        let mut moments: Vec<(f32, bool)> = Vec::new();
        for n in self.bar_notes(bar) {
            match moments.last_mut() {
                Some((pos, signed)) if (n.pos - *pos).abs() < 0.0005 => *signed |= n.marked,
                _ => moments.push((n.pos, n.marked)),
            }
        }
        Spacing::new(&moments, layout.bar_w, layout.sp, if self.says_metre(bar) { 3.4 } else { 0.0 })
    }

    /// turn to the page `t` is on, a bar before the last one runs out
    pub fn follow(&mut self, t: f32, layout: &SheetLayout, dt: f32) {
        self.first = first_bar(self.first, self.eng.measure_at(t), layout.bars_shown, self.eng.bars);
        let target = self.first as f32;
        let away = target - self.view;
        if away.abs() > layout.bars_shown as f32 || away.abs() < 0.002 {
            self.view = target;
        } else {
            self.view += away * (1.0 - (-8.0 * dt).exp());
        }
    }

    /// open at a bar and stay there
    pub fn open_at(&mut self, bar: usize) {
        self.first = bar.min(self.eng.bars.saturating_sub(1));
        self.view = self.first as f32;
    }

    /// where bar `bar` is on the page
    pub fn bar_place(&self, layout: &SheetLayout, bar: usize) -> Rect {
        Rect::new(layout.lane.x + (bar as f32 - self.view) * layout.bar_w, layout.area.y, layout.bar_w, layout.area.h)
    }

    /// the moment under a click on the page
    pub fn time_at(&self, layout: &SheetLayout, x: f32) -> Option<f32> {
        if !(layout.lane.x..layout.lane.x + layout.lane.w).contains(&x) {
            return None;
        }
        let across = (x - layout.lane.x) / layout.bar_w + self.view;
        let bar = (across as usize).min(self.eng.bars - 1);
        let pos = self.spacing(bar, layout).pos((across - bar as f32) * layout.bar_w);
        Some(self.eng.time_in_measure(bar, pos))
    }

    /// the bar under a point on the page, or the nearest
    pub fn bar_at(&self, layout: &SheetLayout, x: f32) -> usize {
        let across = (x - layout.lane.x) / layout.bar_w + self.view;
        (across.max(0.0) as usize).min(self.eng.bars - 1)
    }

    /// The part of the page a stretch of the piece covers, if it is in view,
    /// and whether its end is.
    pub fn stretch(&self, layout: &SheetLayout, (from, to): (f32, f32)) -> Option<(Rect, bool)> {
        // a stretch of whole bars goes from line to line
        let edge = |t: f32| {
            let bar = self.eng.measure_at(t + 0.01);
            let place = self.eng.place_in_measure(bar, t);
            let across = match place {
                p if p < 0.01 => 0.0,
                p if p > 0.99 => layout.bar_w,
                p => self.spacing(bar, layout).x(p),
            };
            layout.lane.x + (bar as f32 - self.view) * layout.bar_w + across
        };
        let (left, right) = (layout.lane.x, layout.lane.x + layout.lane.w);
        let (a, b) = (edge(from), edge(to));
        let (x, end) = (a.max(left), b.min(right));
        let area = layout.area;
        (end - x > 1.0).then(|| (Rect::new(x, area.y, end - x, area.h), b <= right + 1.0))
    }

    /// `t` is the moment that sounds; without it, the page just lies there
    pub fn draw(&self, layout: &SheetLayout, t: Option<f32>, hands: (bool, bool), fonts: &Fonts) {
        letters_last(|| self.draw_front(layout, fonts));
        // the bars, sliding past the front when the page turns
        let slid = layout.lane;
        clip_to(Rect::new(slid.x - 2.0, slid.y - 40.0, slid.w + 4.0, slid.h + 60.0), || letters_last(|| self.draw_bars(layout, t, hands, fonts)));
    }

    /// the front of the page, which stays put
    fn draw_front(&self, layout: &SheetLayout, fonts: &Fonts) {
        let sp = layout.sp;
        let em = sp * 4.0;
        let music = &fonts.music;
        let staves = layout.staves.min(self.clefs.len());
        let (top, foot) = (layout.y(0, 4.0), layout.foot(staves - 1));
        let left = layout.area.x;

        for (staff, clef) in self.clefs.iter().enumerate() {
            for line in 0..5 {
                draw_rectangle(left, layout.y(staff, line as f32) - 0.5, layout.area.w, 1.0, alpha(theme().ink, 0.55));
            }
            let (sign, line) = if *clef == Clef::Treble { (G_CLEF, 1.0) } else { (F_CLEF, 3.0) };
            glyph(music, sign, left + sp, layout.y(staff, line), em, theme().ink);
            let mut x = left + sp * 4.6;
            for height in clef.signature(self.eng.key_sig) {
                glyph(music, accidental(self.eng.key_sig.signum() as i32), x, layout.y(staff, height), em, theme().ink);
                x += sp * 1.05;
            }
            let time_sig = self.eng.metres[(self.view.round() as usize).min(self.eng.bars - 1)].0;
            time_signature(music, time_sig, x + sp * if self.eng.time_sig.0 > 9 { 2.1 } else { 1.4 }, layout, staff);
        }
        draw_rectangle(left, top - 0.5, 1.5, foot - top + 1.0, theme().ink);
        if staves == 2 {
            let tall = foot - top;
            glyph(music, BRACE, left - 4.0 - tall * 0.08, foot, tall, theme().ink);
        } else if staves > 2 {
            draw_rectangle(left - sp, top - sp * 0.3, sp * 0.45, foot - top + sp * 0.6, theme().ink);
        }
    }

    fn draw_bars(&self, layout: &SheetLayout, t: Option<f32>, hands: (bool, bool), fonts: &Fonts) {
        let sp = layout.sp;
        let music = &fonts.music;
        let staves = layout.staves.min(self.clefs.len());
        let (top, foot) = (layout.y(0, 4.0), layout.foot(staves - 1));
        if let Some(t) = t {
            let bar = self.eng.measure_at(t);
            let place = self.spacing(bar, layout).x(self.eng.place_in_measure(bar, t));
            let x = layout.lane.x + (bar as f32 - self.view) * layout.bar_w + place;
            let wide = sp * 3.4;
            fill(x - wide / 2.0, top - sp * 2.2, wide, foot - top + sp * 5.2, sp * 0.9, theme().marker());
        }
        let last = ((self.view + layout.bars_shown as f32).ceil() as usize).min(self.eng.bars);
        for bar in self.view as usize..last {
            let x = layout.lane.x + (bar as f32 - self.view) * layout.bar_w;
            let spacing = self.spacing(bar, layout);
            if t.is_some() {
                fonts.draw(&(bar + 1).to_string(), x + 3.0, layout.area.y + 14.0, 12.0, Weight::Regular, alpha(theme().ink, SOFT));
            }
            if bar + 1 == self.eng.bars {
                let end = x + layout.bar_w;
                draw_rectangle(end - sp * 1.3, top, 1.0, foot - top, theme().ink);
                draw_rectangle(end - sp * 0.6, top, sp * 0.6, foot - top, theme().ink);
            }
            if bar > 0 {
                draw_rectangle(x - 0.5, top, 1.0, foot - top, alpha(theme().ink, 0.8));
            }
            if self.says_metre(bar) {
                for staff in 0..staves {
                    time_signature(music, self.eng.metres[bar].0, x + sp * 2.3, layout, staff);
                }
            }
            self.draw_bar(bar, x, &spacing, layout, hands, music);
        }
    }

    fn draw_bar(&self, bar: usize, x: f32, spacing: &Spacing, layout: &SheetLayout, hands: (bool, bool), music: &Font) {
        let span = self.eng.metres[bar].1;
        for (staff, clef) in self.clefs.iter().enumerate() {
            let mut chords: Vec<Chord> = Vec::new();
            for n in self.bar_notes(bar).iter().filter(|n| n.staff == staff) {
                let height = clef.height(n.step);
                match chords.last_mut() {
                    Some(c) if (c.pos - n.pos).abs() < 0.0005 => {
                        c.notes.push(n);
                        c.low = c.low.min(height);
                        c.high = c.high.max(height);
                        c.dur = c.dur.min(n.dur);
                    }
                    _ => chords.push(Chord { x: x + spacing.x(n.pos), pos: n.pos, notes: vec![n], low: height, high: height, dur: n.dur }),
                }
            }
            chords.iter_mut().for_each(|c| c.notes.sort_by_key(|n| (n.step, n.alter)));

            let mut rest = &chords[..];
            while let Some(first) = rest.first() {
                let beat = |c: &Chord| (c.pos / span + 0.001) as u32;
                let joined = if first.dur.flagged() { rest.iter().take_while(|c| c.dur.flagged() && beat(c) == beat(first)).count() } else { 1 };
                let (group, after) = rest.split_at(joined);
                rest = after;
                Group { chords: group, staff, layout, hands, music }.draw(*clef);
            }
        }
    }
}

/// one number above the other, around `middle`
fn time_signature(music: &Font, (beats, unit): (u8, u8), middle: f32, layout: &SheetLayout, staff: usize) {
    let sp = layout.sp;
    for (number, line) in [(beats as u32, 3.0), (1 << unit, 1.0)] {
        let digits: Vec<char> = number.to_string().chars().filter_map(|d| char::from_u32(TIME_DIGITS + d.to_digit(10)?)).collect();
        let start = middle - digits.len() as f32 * sp * 0.88;
        for (i, digit) in digits.iter().enumerate() {
            glyph(music, *digit, start + i as f32 * sp * 1.76, layout.y(staff, line), sp * 4.0, theme().ink);
        }
    }
}

/// chords that share a beam, or one on its own
struct Group<'a> {
    chords: &'a [Chord<'a>],
    staff: usize,
    layout: &'a SheetLayout,
    /// left, right; a muted hand is printed fainter
    hands: (bool, bool),
    music: &'a Font,
}

impl Group<'_> {
    fn ink(&self, chord: &Chord) -> Color {
        let plays = if chord.notes[0].hand == Hand::L { self.hands.0 } else { self.hands.1 };
        alpha(theme().ink, if plays { 1.0 } else { 0.35 })
    }

    fn draw(&self, clef: Clef) {
        let sp = self.layout.sp;
        let low = self.chords.iter().map(|c| c.low).fold(f32::MAX, f32::min);
        let high = self.chords.iter().map(|c| c.high).fold(f32::MIN, f32::max);
        // stems point towards the middle of the staff
        let up = high - 2.0 < 2.0 - low;
        for chord in self.chords {
            self.draw_heads(chord, clef, up);
        }

        let thin = (sp * 0.13).max(1.0);
        let stem_x = |c: &Chord| c.x + if up { HEAD_W * 0.5 * sp - thin } else { -HEAD_W * 0.5 * sp };
        // the note nearest the end of the stem, and the one furthest from it
        let near = |c: &Chord| self.layout.y(self.staff, if up { c.high } else { c.low });
        let far = |c: &Chord| self.layout.y(self.staff, if up { c.low } else { c.high });
        let dir = if up { -1.0 } else { 1.0 };
        let stem = |c: &Chord, tip: f32| {
            let (a, b) = (far(c).min(tip), far(c).max(tip));
            draw_rectangle(stem_x(c), a, thin, b - a, self.ink(c));
        };

        let (first, last) = (&self.chords[0], &self.chords[self.chords.len() - 1]);
        if self.chords.len() == 1 {
            if first.dur != Dur::Whole {
                let middle = self.layout.y(self.staff, 2.0);
                // long enough to reach the middle line
                let tip = near(first) + dir * 3.4 * sp;
                let tip = if up { tip.min(middle) } else { tip.max(middle) };
                stem(first, tip);
                if first.dur.flagged() {
                    glyph(self.music, flag(first.dur, up), stem_x(first), tip, sp * 4.0, self.ink(first));
                }
            }
            return;
        }

        // the beam leans the way the notes go, gently, and clears every head
        let across = (stem_x(last) - stem_x(first)).max(1.0);
        let lean = ((near(last) - near(first)) * 0.45).clamp(-1.3 * sp, 1.3 * sp) / across;
        let fast = self.chords.iter().any(|c| c.dur == Dur::Sixteenth);
        let clearance = dir * sp * if fast { 3.2 } else { 2.7 };
        let needed = self.chords.iter().map(|c| near(c) + clearance - lean * (stem_x(c) - stem_x(first)));
        let base = if up { needed.fold(f32::MAX, f32::min) } else { needed.fold(f32::MIN, f32::max) };
        let beam_y = |x: f32| base + lean * (x - stem_x(first));
        let thick = sp * 0.5;
        let beam = |from: f32, to: f32, level: f32, color: Color| {
            // measured from the tips of the stems back towards the heads
            let (a, b) = (level * 0.8 * sp, level * 0.8 * sp + thick);
            let at = |x: f32, off: f32| vec2(x, beam_y(x) - dir * off);
            quad([at(from, a), at(to, a), at(to, b), at(from, b)], color);
        };
        for (i, chord) in self.chords.iter().enumerate() {
            stem(chord, beam_y(stem_x(chord)));
            let color = self.ink(chord);
            let x = stem_x(chord);
            let next = self.chords.get(i + 1);
            if let Some(next) = next {
                beam(x, stem_x(next) + thin, 0.0, color);
            }
            if chord.dur == Dur::Sixteenth {
                let short = |c: Option<&Chord>| c.is_some_and(|c| c.dur == Dur::Sixteenth);
                let before = i.checked_sub(1).and_then(|i| self.chords.get(i));
                match next {
                    Some(next) if next.dur == Dur::Sixteenth => beam(x, stem_x(next) + thin, 1.0, color),
                    // alone among longer notes: a stub, towards the group
                    Some(_) if !short(before) => beam(x, x + sp * 1.1, 1.0, color),
                    None if !short(before) => beam(x - sp * 1.1, x + thin, 1.0, color),
                    _ => {}
                }
            }
        }
    }

    fn draw_heads(&self, chord: &Chord, clef: Clef, up: bool) {
        let (sp, staff) = (self.layout.sp, self.staff);
        let color = self.ink(chord);
        let half = HEAD_W * 0.5 * sp;

        // two notes a step apart can't share a side of the stem
        let count = chord.notes.len();
        let mut aside = vec![false; count];
        let order: Vec<usize> = if up { (0..count).collect() } else { (0..count).rev().collect() };
        for pair in order.windows(2) {
            aside[pair[1]] = !aside[pair[0]] && (chord.notes[pair[0]].step - chord.notes[pair[1]].step).abs() <= 1;
        }
        let shift = |i: usize| if !aside[i] { 0.0 } else if up { half * 1.9 } else { -half * 1.9 };

        let widest = aside.contains(&true);
        let (from, to) = (chord.x - half - if widest && !up { half * 1.9 } else { 0.0 }, chord.x + half + if widest && up { half * 1.9 } else { 0.0 });
        for line in ledger_lines(chord.low, chord.high) {
            draw_rectangle(from - sp * 0.4, self.layout.y(staff, line) - 0.5, to - from + sp * 0.8, 1.0, color);
        }

        // signs stack leftwards when they would touch
        let mut columns: Vec<f32> = Vec::new();
        for (i, n) in chord.notes.iter().enumerate().rev() {
            let height = clef.height(n.step);
            let y = self.layout.y(staff, height);
            glyph(self.music, head(n.dur), chord.x - half + shift(i), y, sp * 4.0, color);
            if n.dotted {
                let on_line = height.fract() == 0.0;
                disc(to + sp * 0.55, self.layout.y(staff, height + if on_line { 0.5 } else { 0.0 }), (sp * 0.2).max(1.0), color);
            }
            if n.marked {
                let column = columns.iter().position(|lowest| lowest - height >= 3.0).unwrap_or(columns.len());
                if column == columns.len() {
                    columns.push(height);
                } else {
                    columns[column] = height;
                }
                glyph(self.music, accidental(n.alter), from - sp * (1.25 + 1.1 * column as f32), y, sp * 4.0, color);
            }
        }
    }
}

/// The first bar to show while `playing` sounds. The page turns as its last bar
/// begins, so the next one is always in sight, and the final page is full.
fn first_bar(current: usize, playing: usize, shown: usize, bars: usize) -> usize {
    let on_page = playing >= current && (playing + 1 < current + shown || shown == 1 && playing == current);
    let first = if on_page { current } else { playing };
    first.min(bars.saturating_sub(shown))
}

/// the lines a chord needs beyond the five of the staff, as heights
fn ledger_lines(low: f32, high: f32) -> impl Iterator<Item = f32> {
    let below = (low.ceil() as i32..0).map(|line| line as f32);
    let above = (5..=high.floor() as i32).map(|line| line as f32);
    below.chain(above)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::{read_midi, MidiOptions};
    use crate::render::sheet_model::{engrave, key_alterations};

    fn canon() -> SheetRenderer {
        let data = include_bytes!("../../assets/canon-mids/canon_per_3_violini_e_basso.mid");
        SheetRenderer::new(engrave(&read_midi(data, &MidiOptions::default()).unwrap()))
    }

    fn layout() -> SheetLayout {
        SheetLayout {
            area: Rect::new(20.0, 80.0, 1280.0, 240.0),
            sp: 6.0,
            stride: 50.0,
            first_foot: 140.0,
            staves: 4,
            lane: Rect::new(100.0, 80.0, 1200.0, 240.0),
            bars_shown: 3,
            bar_w: 400.0,
        }
    }

    #[test]
    fn the_page_turns_one_bar_early() {
        assert_eq!(first_bar(0, 0, 3, 40), 0);
        assert_eq!(first_bar(0, 1, 3, 40), 0);
        // the third bar is the last in sight, so the page turns as it begins
        assert_eq!(first_bar(0, 2, 3, 40), 2);
        assert_eq!(first_bar(2, 3, 3, 40), 2);
        assert_eq!(first_bar(2, 4, 3, 40), 4);
        assert_eq!(first_bar(4, 0, 3, 40), 0, "going back turns back");
        assert_eq!(first_bar(37, 39, 3, 40), 37, "the last page stays full");
        assert_eq!(first_bar(5, 5, 1, 40), 5);
        assert_eq!(first_bar(5, 6, 1, 40), 6);
    }

    #[test]
    fn a_click_on_a_note_lands_on_that_note() {
        let (sheet, layout) = (canon(), layout());
        for bar in 0..3 {
            let spacing = sheet.spacing(bar, &layout);
            for n in sheet.bar_notes(bar) {
                let x = layout.lane.x + bar as f32 * layout.bar_w + spacing.x(n.pos);
                let t = sheet.time_at(&layout, x).unwrap();
                assert!((t - n.t).abs() < 0.02, "bar {bar}: clicked {} and got {t}", n.t);
            }
        }
        assert!(sheet.time_at(&layout, 10.0).is_none());
    }

    #[test]
    fn crowded_bars_still_fit() {
        let moments: Vec<(f32, bool)> = (0..32).map(|i| (i as f32 / 32.0, true)).collect();
        let spacing = Spacing::new(&moments, 300.0, 7.0, 0.0);
        let xs: Vec<f32> = moments.iter().map(|m| spacing.x(m.0)).collect();
        assert!(xs.windows(2).all(|w| w[1] > w[0]));
        assert!(*xs.last().unwrap() < 300.0);
    }

    #[test]
    fn signatures_sit_on_the_letters_they_change() {
        for clef in [Clef::Treble, Clef::Bass] {
            for key_sig in [7i8, -7] {
                let changed = key_alterations(key_sig);
                let heights: Vec<f32> = clef.signature(key_sig).collect();
                assert_eq!(heights.len(), 7);
                let mut letters = Vec::new();
                for (i, height) in heights.iter().enumerate() {
                    assert!((-0.5..=4.5).contains(height), "sign {i} of {key_sig} in {clef:?} is at {height}");
                    let letter = (clef.foot() + (height * 2.0) as i32).rem_euclid(7);
                    assert_ne!(changed[letter as usize], 0);
                    letters.push(letter);
                    // the first few match a smaller signature's letters
                    let fewer = key_alterations(key_sig.signum() * (i as i8 + 1));
                    assert_ne!(fewer[letter as usize], 0, "sign {i} of {key_sig} in {clef:?}");
                }
                letters.sort();
                letters.dedup();
                assert_eq!(letters.len(), 7, "each letter once");
            }
        }
    }

    #[test]
    fn ledger_lines_reach_the_note_and_no_further() {
        let lines = |low: f32, high: f32| ledger_lines(low, high).collect::<Vec<_>>();
        assert_eq!(lines(-1.0, 0.0), [-1.0], "middle C under the treble staff");
        assert_eq!(lines(-1.5, 0.0), [-1.0], "the space under that rests on the same line");
        assert_eq!(lines(-2.0, 4.0), [-2.0, -1.0]);
        assert!(lines(-0.5, 4.5).is_empty());
        assert_eq!(lines(3.0, 5.5), [5.0]);
        assert_eq!(lines(-1.0, 7.0), [-1.0, 5.0, 6.0, 7.0], "a wide chord needs both");
    }

    #[test]
    fn canon_has_four_staves() {
        let sheet = canon();
        assert_eq!(sheet.clefs, [Clef::Treble, Clef::Treble, Clef::Treble, Clef::Bass]);
    }
}
