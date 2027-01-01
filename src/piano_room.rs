//! A piano and nothing else: choose one, and play it with a MIDI keyboard, the
//! letters on this one, or the mouse. What you play rises from the keys, and
//! a chord says what it is called.

use std::time::Instant;

use macroquad::prelude::*;

use crate::i18n::say;
use crate::app::{piano_of, App};
use crate::chords::{name_held, MIXED};
use crate::chrome::ROW;
use crate::input::{Input, Touch};
use crate::motion::towards;
use crate::pane::{add_sound, Pane, Tab};
use crate::pianos::Piano;
use crate::render::gfx::{clip_to, disc, fade, fill, mix, round_off, shadow, smooth, stroke, Shape};
use crate::render::palette::{Palette, SOFT};
use crate::render::piano::{draw_keyboard, KeyLight, KeyWords, PianoLayout};
use crate::render::theme::theme;
use crate::render::words::Weight;
use crate::reverb::Room;
use crate::studio::page::keep_label;
use crate::ui::{draw_icon, Face, Icon, Lights, Ui};

/// how fast notes rise, in points a second
const RISES: f32 = 130.0;
const CARD_H: f32 = 62.0;
const CARD_W: f32 = 226.0;
const GAP: f32 = 10.0;
/// what is beneath the keys
const FOOT: f32 = 118.0;
const ROUND: f32 = 18.0;
/// a chord is still there to read for this long, in seconds
const LINGERS: f32 = 1.6;

/// one note on its way up
struct Rising {
    pitch: u8,
    vel: u8,
    began: Instant,
    /// the key came up
    ended: Option<Instant>,
    /// but a pedal keeps it sounding
    rings: bool,
}

#[derive(Default)]
pub struct PianoRoom {
    /// the keys, where they were drawn last
    keys: Option<PianoLayout>,
    rising: Vec<Rising>,
    /// how much of what was played has been taken up
    heard: usize,
    light: Vec<f32>,
    /// the last chord, and how much of it there is to see
    chord: (String, String),
    seen: f32,
    /// when a chord was last held, by the clock of the window
    held_at: f32,
    /// how much of the piano's name there is to see, while nobody plays
    calm: f32,
    /// how far the row of pianos is pushed along, and where it is going
    along: f32,
    wants: f32,
    /// the piano that was brought into view last
    brought: String,
    pedals: [f32; 3],
}

impl PianoRoom {
    /// the keys, to play on
    pub fn keys(&self) -> Option<&PianoLayout> {
        self.keys.as_ref()
    }

    /// nobody is here any more
    pub fn leave(&mut self) {
        self.keys = None;
        self.rising.clear();
    }

    pub fn head(&self, app: &mut App, pane: &mut Pane, ui: &mut Ui, x: f32, end: f32) {
        let listening: Vec<&str> = app.input.listening().collect();
        let (dot, said) = match listening.as_slice() {
            [] => (theme().idle, say("No MIDI keyboard found. Plug one in and it works at once").to_string()),
            [one] => (theme().accent, crate::say!("“{name}” is connected", name = one)),
            many => (theme().accent, crate::say!("{n} keyboards are connected", n = many.len())),
        };
        ui.text(say("Piano"), x, ROW + 2.0, 24.0, Weight::Semi, 1.0);
        let keep_w = ui.button_width(None, keep_label());
        let keeps = app.memory.has_music() && end - x > 640.0;
        let room = end - x - 60.0 - if keeps { keep_w + 20.0 } else { 0.0 };
        let said = ui.fonts.fit(&said, 13.0, Weight::Regular, room);
        let line = Rect::new(x - 6.0, ROW + 7.0, ui.fonts.width(&said, 13.0, Weight::Regular) + 26.0, 20.0);
        let hover = ui.hover(line);
        disc(x + 4.0, ROW + 16.0, 3.5, ui.tone(dot));
        ui.text(&said, x + 15.0, ROW + 20.5, 13.0, Weight::Regular, SOFT + (1.0 - SOFT) * hover);
        if ui.clicked(line) {
            pane.open(Tab::Keyboard);
        }
        if ui.icon(end - 17.0, ROW, Icon::Tune) {
            pane.open(Tab::Sound);
        }
        if keeps && ui.button(Rect::new(end - 48.0 - keep_w, ROW - 19.0, keep_w, 38.0), None, keep_label(), Face::Plain) {
            app.keep_playing();
        }
    }

    pub fn update_and_draw(&mut self, app: &mut App, ui: &mut Ui, below: Rect, (x, w): (f32, f32)) {
        self.follow(app);
        let y = below.y + 8.0;
        self.pianos(app, ui, Rect::new(x, y, w, CARD_H));

        let keys_h = (below.h * 0.23).clamp(80.0, (w / 52.0 * 6.6).max(80.0)).round();
        let foot = below.y + below.h - FOOT;
        let whole = Rect::new(x, y + CARD_H + 14.0, w, (foot - y - CARD_H - 14.0).max(keys_h + 60.0));
        let stage = Rect { h: whole.h - keys_h, ..whole };
        let keys = PianoLayout::fit(Rect::new(x, stage.y + stage.h, w, keys_h));
        self.stage(app, ui, stage, &keys);
        self.keyboard(app, ui, &keys);
        round_off(whole, ROUND, theme().page);
        Shape::new(whole, ROUND).outline(1.0, theme().edge);
        self.controls(app, ui, Rect::new(x, whole.y + whole.h, w, FOOT));
        self.keys = Some(keys);
    }

    /// what was played since the last frame
    fn follow(&mut self, app: &App) {
        let count = app.memory.count();
        // what was played before you came in is not to be seen
        if self.keys.is_none() {
            self.heard = count;
        }
        let news: Vec<(Instant, Input)> = app.memory.after(self.heard).collect();
        self.heard = count;
        for (at, input) in news {
            match input {
                Input::Key(note) => {
                    let down = self.rising.iter_mut().filter(|r| r.pitch == note.pitch && (r.ended.is_none() || r.rings && note.on));
                    down.for_each(|r| {
                        r.ended.get_or_insert(at);
                        r.rings = !note.on && (app.hands.pedal >= 64 || app.hands.sostenuto);
                    });
                    if note.on {
                        self.rising.push(Rising { pitch: note.pitch, vel: note.vel, began: at, ended: None, rings: false });
                    }
                }
                Input::Pedal(down) if down < 64 => self.rising.iter_mut().for_each(|r| r.rings = false),
                Input::Sostenuto(false) => self.rising.iter_mut().for_each(|r| r.rings &= app.hands.pedal >= 64),
                _ => {}
            }
        }
        // a key may have been let go of behind our back
        let now = Instant::now();
        for risen in self.rising.iter_mut().filter(|r| r.ended.is_none() && !app.hands.keys.contains_key(&r.pitch)) {
            risen.ended = Some(now);
        }
    }

    // ---- the pianos ----

    fn pianos(&mut self, app: &mut App, ui: &mut Ui, row: Rect) {
        let sounds = app.registry.sounds.clone();
        let offers: Vec<&'static Piano> = app.pianos_to_get().collect();
        let count = sounds.len() + offers.len() + 1;
        // they share the row if they fit in it
        let card_w = ((row.w + GAP) / count as f32 - GAP).clamp(CARD_W, CARD_W * 1.3).floor();
        let step = card_w + GAP;
        let most = (count as f32 * step - GAP - row.w).max(0.0);
        let chosen = sounds.iter().position(|s| s.id == app.settings.sound_id).unwrap_or(0);
        if self.brought != app.settings.sound_id {
            let first = self.brought.is_empty();
            self.brought = app.settings.sound_id.clone();
            let at = chosen as f32 * step;
            self.wants = self.wants.clamp((at + card_w + 40.0 - row.w).max(0.0), (at - 40.0).max(0.0));
            if first {
                self.along = self.wants;
            }
        }
        if ui.hovering(row) {
            self.wants -= ui.wheel();
        }
        let page = (row.w / step).floor().max(1.0) * step;
        self.wants = self.wants.clamp(0.0, most);
        self.along = towards(self.along, self.wants, ui.step(), 14.0).clamp(0.0, most);

        // the arrows come first: they lie on the cards
        let (cy, more, less) = (row.y + row.h / 2.0, self.along < most - 1.0, self.along > 1.0);
        let left = Rect::new(row.x - 4.0, cy - 17.0, 34.0, 34.0);
        let right = Rect::new(row.x + row.w - 30.0, cy - 17.0, 34.0, 34.0);
        if less && ui.clicked(left) {
            self.wants = ((self.wants - page) / step).round() * step;
        }
        if more && ui.clicked(right) {
            self.wants = ((self.wants + page) / step).round() * step;
        }

        let along = self.along.round();
        let place = |i: usize| Rect::new(row.x + i as f32 * step - along, row.y, card_w, row.h);
        let window = Rect::new(row.x - 1.0, row.y - 1.0, row.w + 2.0, row.h + 2.0);
        clip_to(window, || {
            for (i, sound) in sounds.iter().enumerate() {
                let here = i == chosen;
                let about = match (here && app.sound_is_coming(), piano_of(sound)) {
                    (true, _) => say("Loading").to_string(),
                    (_, Some(piano)) => piano.display_about().to_string(),
                    _ if sound.origin == "builtin" => say("Comes with the app").into(),
                    _ if sound.origin == "user" => say("Yours").into(),
                    _ => app.extensions.iter().find(|e| e.id == sound.origin).map(|e| e.name.clone()).unwrap_or_default(),
                };
                let instrument = piano_of(sound).map_or(sound.name.clone(), |piano| format!("{} {}", sound.name, piano.about));
                let card = Card { build: Some(Build::of(&instrument)), name: sound.display_name(), about: &about, chosen: here, ..Card::default() };
                if card.draw(ui, place(i), window) && !here {
                    app.settings.sound_id = sound.id.clone();
                    app.unsaved = true;
                }
            }
            for (i, piano) in offers.iter().enumerate() {
                let coming = app.downloading(piano).map(|d| d.progress());
                let about = match coming {
                    None => crate::say!("{about}, {size}", about = piano.display_about(), size = piano.megabytes()),
                    Some(Some(part)) => crate::say!("Downloading, {percent}%", percent = crate::i18n::fixed((part * 100.0).floor(), 0)),
                    Some(None) => say("Unpacking").into(),
                };
                let icon = if coming.is_some() { Icon::Close } else { Icon::Fetch };
                let card = Card { build: Some(Build::of(&format!("{} {}", piano.name, piano.about))), name: piano.display_name(), about: &about, icon: Some(icon), part: coming.map(|c| c.unwrap_or(1.0)), ..Card::default() };
                if card.draw(ui, place(sounds.len() + i), window) {
                    if coming.is_some() { app.stop_downloading(piano) } else { app.download_piano(piano) }
                }
            }
            let card = Card { name: say("Add your own"), about: say("Any SoundFont file"), icon: Some(Icon::Plus), ..Card::default() };
            if card.draw(ui, place(count - 1), window) {
                add_sound(app);
            }
        });
        for (there, rect, points) in [(less, left, -1.0), (more, right, 1.0)] {
            if there {
                let (cx, hover) = (rect.x + 17.0, ui.hover(rect));
                shadow(Rect::new(cx - 15.0, cy - 14.0, 30.0, 30.0), 15.0, 8.0, Color::new(0.0, 0.0, 0.0, 0.16));
                disc(cx, cy, 15.0, mix(theme().page, theme().panel, hover));
                Shape::new(Rect::new(cx - 15.0, cy - 15.0, 30.0, 30.0), 15.0).outline(1.0, theme().edge);
                stroke(&[vec2(cx - 2.2 * points, cy - 4.6), vec2(cx + 2.4 * points, cy), vec2(cx - 2.2 * points, cy + 4.6)], false, 1.5, ui.ink(1.0));
            }
        }
    }

    // ---- the notes ----

    fn stage(&mut self, app: &mut App, ui: &mut Ui, stage: Rect, keys: &PianoLayout) {
        draw_rectangle(stage.x, stage.y, stage.w, stage.h, theme().side);
        for c in (24..=108).step_by(12) {
            draw_rectangle(keys.x[c].round(), stage.y, 1.0, stage.h, theme().line);
        }
        let now = Instant::now();
        let up = |at: Instant| stage.y + stage.h - now.duration_since(at).as_secs_f32() * RISES;
        self.rising.retain(|r| r.ended.is_none_or(|end| up(end) > stage.y - 4.0));
        let step = ui.step();
        clip_to(stage, || {
            for note in &self.rising {
                let (top, foot) = (up(note.began).max(stage.y - 20.0), note.ended.map_or(stage.y + stage.h + 8.0, up));
                let i = note.pitch as usize;
                let inset = (keys.w[i] * 0.09).max(0.75);
                let rect = Rect::new(keys.x[i] + inset, top, keys.w[i] - inset * 2.0, (foot - top).max(5.0));
                // gone before it gets to the edge
                let there = smooth(stage.y, stage.y + 70.0, foot);
                let shape = Shape::new(rect, (rect.w * 0.3).min(6.0));
                let loud = 0.62 + 0.38 * note.vel as f32 / 127.0;
                if note.ended.is_none() {
                    shape.fill(fade(theme().accent, loud));
                    shape.outline(1.0, fade(theme().accent_edge, 0.7));
                } else {
                    // what no longer sounds is only a trace
                    let rings = if note.rings { 0.5 } else { 0.0 };
                    shape.fill(fade(mix(theme().idle, theme().accent, rings), there * loud * 0.85));
                }
            }
        });

        // what you hold; with the pedal down, what you held counts as well
        let held: Vec<u8> = app.hands.keys.keys().copied().collect();
        let sounding: Vec<u8> = self.rising.iter().filter(|r| r.ended.is_none() || r.rings).map(|r| r.pitch).collect();
        let named = name_held(&sounding, &MIXED).or_else(|| name_held(&held, &MIXED));
        let playing = !sounding.is_empty();
        if let Some(chord) = named {
            self.chord = chord;
            self.held_at = ui.time;
        }
        let read = playing && !self.chord.0.is_empty() || ui.time - self.held_at < LINGERS && self.held_at > 0.0;
        if !playing && self.seen < 0.01 {
            self.chord = Default::default();
        }
        self.seen = towards(self.seen, read as u8 as f32, step, if read { 26.0 } else { 6.0 });
        let empty = self.rising.is_empty() && !read;
        self.calm = towards(self.calm, empty as u8 as f32, step, if empty { 3.0 } else { 14.0 });

        let (cx, cy) = (stage.x + stage.w / 2.0, stage.y + stage.h * 0.42);
        let big = (stage.h * 0.2).clamp(30.0, 72.0);
        if self.seen > 0.01 {
            ui.centred(&self.chord.0, cx, cy - big * 0.2, big, Weight::Semi, self.seen);
            ui.centred(&self.chord.1, cx, cy + big * 0.62, 15.0, Weight::Regular, SOFT * self.seen);
        }
        if self.calm > 0.01 {
            self.name(app, ui, cx, cy, stage.w);
        }
    }

    /// while nobody plays: the piano it is, and its neighbours to either side
    fn name(&mut self, app: &mut App, ui: &mut Ui, cx: f32, cy: f32, room: f32) {
        let there = self.calm;
        let Some(sound) = app.registry.sound(&app.settings.sound_id).cloned() else { return };
        let size = (room / 28.0).clamp(20.0, 34.0);
        let name = ui.fonts.fit(sound.display_name(), size, Weight::Semi, room - 160.0);
        ui.centred(&name, cx, cy - 14.0, size, Weight::Semi, there);
        let how = if app.settings.virtual_piano { say("Play a MIDI keyboard, the letters on this one, or click the keys") } else { say("Play a MIDI keyboard, or click the keys") };
        ui.centred(&ui.fonts.fit(how, 14.0, Weight::Regular, room - 40.0), cx, cy + 22.0, 14.0, Weight::Regular, SOFT * there);
        if there > 0.6 && app.registry.sounds.len() > 1 {
            let half = ui.fonts.width(&name, size, Weight::Semi) / 2.0 + 34.0;
            for (at, by, points) in [(cx - half, -1, -1.0), (cx + half, 1, 1.0)] {
                let rect = Rect::new((at - 17.0).round(), (cy - 31.0).round(), 34.0, 34.0);
                let hover = ui.hover(rect);
                Shape::new(rect, 9.0).fill(ui.ink(0.07 * hover));
                let (x, y) = (rect.x + 17.0, rect.y + 17.0);
                stroke(&[vec2(x - 2.8 * points, y - 6.0), vec2(x + 3.2 * points, y), vec2(x - 2.8 * points, y + 6.0)], false, 1.7, ui.ink((SOFT + (1.0 - SOFT) * hover) * there));
                if ui.clicked(rect) {
                    app.other_piano(by);
                }
            }
        }
    }

    fn keyboard(&mut self, app: &App, ui: &Ui, keys: &PianoLayout) {
        self.light.resize(128, 0.0);
        let mut lights = [None; 128];
        for (pitch, light) in self.light.iter_mut().enumerate() {
            let held = app.hands.keys.contains_key(&(pitch as u8));
            *light = towards(*light, held as u8 as f32, ui.step(), if held { 60.0 } else { 16.0 });
            lights[pitch] = (*light > 0.01).then_some(KeyLight { on: *light, hand: None });
        }
        let palette = Palette { ground: theme().page, ..app.palette() };
        draw_keyboard(keys, &lights, &palette, Some(&KeyWords { fonts: &ui.fonts, kind: app.settings.note_labels, key_sig: 0 }));
    }

    // ---- what is beneath the keys ----

    fn controls(&mut self, app: &mut App, ui: &mut Ui, foot: Rect) {
        let Rect { x, y, w, .. } = foot;
        let side = (w - 220.0) / 2.0;
        self.sliders(app, ui, Rect::new(x, y, side - 24.0, FOOT));
        self.feet(app, ui, x + w / 2.0, y + 18.0);

        let right = Rect::new(x + w - side + 24.0, y, side - 24.0, FOOT);
        let swell = app.hands.expression;
        // a swell pedal shows itself once it is moved
        let crowded = swell.is_some() && right.w < 330.0;
        let touch_w = if crowded { -24.0 } else { right.w.min(if swell.is_some() { 230.0 } else { 290.0 }) };
        if !crowded {
            let at = Rect::new(right.x + right.w - touch_w, y + 44.0, touch_w, 34.0);
            let about = app.settings.touch.about();
            ui.text(say("Touch"), at.x, y + 32.0, 13.0, Weight::Regular, SOFT);
            if ui.fonts.width(about, 13.0, Weight::Regular) < at.w - 50.0 {
                ui.text_right(about, at.x + at.w, y + 32.0, 13.0, Weight::Regular, SOFT);
            }
            let current = Touch::ALL.iter().position(|t| *t == app.settings.touch).unwrap_or(0);
            if let Some(i) = ui.segments(at, &Touch::ALL.map(Touch::name), current) {
                app.settings.touch = Touch::ALL[i];
                app.unsaved = true;
            }
        }
        if let Some(open) = swell {
            let w = (right.w - touch_w - 24.0).min(180.0);
            let right = Rect::new(right.x + right.w - touch_w - 24.0 - w, y, w, FOOT);
            if let Some(v) = labelled(ui, "swell", say("Swell"), &crate::i18n::percent(open as f32 / 1.27), Rect::new(right.x, y, w, FOOT), open as f32 / 127.0) {
                app.input.push(Input::Dial(crate::input::Dial::Expression, (v * 127.0).round() as u8));
            }
        }
    }

    fn sliders(&mut self, app: &mut App, ui: &mut Ui, at: Rect) {
        let gap = 24.0;
        let w = ((at.w - gap * 2.0) / 3.0).min(180.0);
        let cell = |i: f32| Rect::new(at.x + (w + gap) * i, at.y, w, at.h);
        let volume = app.settings.volume;
        if let Some(v) = labelled(ui, "room-volume", say("Volume"), &crate::i18n::percent(volume * 100.0), cell(0.0), volume) {
            app.settings.volume = (v * 100.0).round() / 100.0;
            app.audio.set_volume(app.settings.volume);
            app.unsaved = true;
        }
        let tone = app.settings.tone;
        let said = if tone == 0.0 { say("As it is").into() } else if tone < 0.0 { crate::say!("{percent}% warmer", percent = crate::i18n::fixed(tone.abs() * 100.0, 0)) } else { crate::say!("{percent}% brighter", percent = crate::i18n::fixed(tone.abs() * 100.0, 0)) };
        if let Some(v) = labelled(ui, "room-tone", say("Tone"), &said, cell(1.0), (tone + 1.0) / 2.0) {
            // it is easy to find the middle again
            let v = v * 2.0 - 1.0;
            app.settings.tone = if v.abs() < 0.07 { 0.0 } else { (v * 100.0).round() / 100.0 };
            app.unsaved = true;
        }
        let (room, amount) = (app.settings.room, app.settings.reverb);
        let amount = if room == Room::None { 0.0 } else { amount };
        let said = if amount == 0.0 { say("None").into() } else { crate::say!("{percent}%", percent = crate::i18n::fixed(amount * 100.0, 0)) };
        if let Some(v) = labelled(ui, "room-reverb", say("Reverb"), &said, cell(2.0), amount) {
            app.settings.reverb = (v * 100.0).round() / 100.0;
            if room == Room::None && v > 0.0 {
                app.settings.room = Room::default();
            }
            app.unsaved = true;
        }
    }

    /// The three pedals. They follow your feet, and a click puts one down
    /// until the next.
    fn feet(&mut self, app: &mut App, ui: &mut Ui, cx: f32, y: f32) {
        let hands = &app.hands;
        let down = [hands.soft, hands.sostenuto as u8 * 127, hands.pedal].map(|v| v as f32 / 127.0);
        let names = [say("Soft"), say("Middle"), say("Sustain")];
        let widths = names.map(|name| ui.fonts.width(name, 12.5, Weight::Regular));
        let apart = widths
            .windows(2)
            .map(|pair| pair[0] / 2.0 + pair[1] / 2.0 + 10.0)
            .fold(62.0, f32::max);
        for (i, name) in names.into_iter().enumerate() {
            let at = &mut self.pedals[i];
            *at = towards(*at, down[i], ui.step(), 40.0);
            let mid = cx + (i as f32 - 1.0) * apart;
            let spot = Rect::new(mid - 29.0, y - 6.0, 58.0, 84.0);
            let hover = ui.glow(spot, Lights::Hover, ui.hovering(spot));
            // it gives way under the foot
            let rect = Rect::new((mid - 13.0).round(), y + 4.0 * *at, 26.0, 46.0);
            let shape = Shape::radii(rect, 5.0, 12.0);
            shape.fill(mix(theme().panel, theme().chosen, hover));
            if *at > 0.01 {
                shape.cut(rect.y + rect.h * (1.0 - *at), f32::MAX).fill(theme().accent);
            }
            shape.outline(1.25, mix(mix(theme().edge, theme().idle, hover), theme().accent_edge, *at));
            ui.centred(name, mid, y + 66.0, 12.5, Weight::Regular, SOFT + (1.0 - SOFT) * hover.max(*at));
            if ui.clicked(spot) {
                let to = if down[i] > 0.0 { 0 } else { 127 };
                app.input.push(match i {
                    0 => Input::Soft(to),
                    1 => Input::Sostenuto(to > 0),
                    _ => Input::Pedal(to),
                });
            }
        }
    }
}

/// a slider with its name above it, and what it is set to
fn labelled(ui: &mut Ui, id: &str, name: &str, said: &str, at: Rect, value: f32) -> Option<f32> {
    ui.text(name, at.x, at.y + 32.0, 13.0, Weight::Regular, SOFT);
    let room = at.w - ui.fonts.width(name, 13.0, Weight::Regular) - 8.0;
    if ui.fonts.width(said, 13.0, Weight::Regular) <= room {
        ui.text_right(said, at.x + at.w, at.y + 32.0, 13.0, Weight::Regular, 1.0);
    }
    ui.slider(id, at.x, at.y + 60.0, at.w, value)
}

/// how a piano is built, to draw it by
#[derive(Clone, Copy, PartialEq, Debug)]
enum Build {
    Grand,
    Upright,
    Electric,
}

impl Build {
    /// by its name, which is all there is to go by
    fn of(name: &str) -> Build {
        let name = name.to_lowercase();
        let any = |words: &[&str]| words.iter().any(|w| name.contains(w));
        if any(&["electric", "rhodes", "wurli", "synth", "epiano", "e-piano", "digital", "dx7"]) {
            Build::Electric
        } else if any(&["upright", "honky", "tack", "player piano", "pianino"]) {
            Build::Upright
        } else {
            Build::Grand
        }
    }

    fn draw(self, cx: f32, cy: f32, size: f32, color: Color) {
        let k = size / 32.0;
        let to = |x: f32, y: f32| vec2(cx + (x - 16.0) * k, cy + (y - 16.0) * k);
        let line = |points: &[(f32, f32)], closed: bool| {
            let points: Vec<Vec2> = points.iter().map(|(x, y)| to(*x, *y)).collect();
            stroke(&points, closed, (1.5 * k).max(1.2), color);
        };
        let curve = |a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)| {
            (0..=14).map(move |i| {
                let (t, u) = (i as f32 / 14.0, 1.0 - i as f32 / 14.0);
                let at = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
                (at(a.0, b.0, c.0, d.0), at(a.1, b.1, c.1, d.1))
            })
        };
        match self {
            Build::Grand => {
                // from above: the long side at the left, the keys in front
                let mut points = vec![(5.0, 27.0), (5.0, 8.0)];
                points.extend(curve((5.0, 8.0), (5.0, 1.5), (14.5, 1.5), (15.5, 8.5)));
                points.extend(curve((15.5, 8.5), (16.5, 15.0), (27.0, 11.5), (27.0, 20.0)));
                points.push((27.0, 27.0));
                line(&points, true);
                line(&[(5.0, 21.5), (27.0, 21.5)], false);
                for x in [10.5, 16.0, 21.5] {
                    line(&[(x, 21.5), (x, 27.0)], false);
                }
            }
            Build::Upright => {
                line(&[(5.0, 4.0), (27.0, 4.0), (27.0, 28.0), (5.0, 28.0)], true);
                line(&[(3.0, 15.0), (29.0, 15.0), (29.0, 19.0), (3.0, 19.0)], true);
                line(&[(10.0, 9.5), (22.0, 9.5)], false);
            }
            Build::Electric => {
                line(&[(3.0, 9.0), (29.0, 9.0), (29.0, 18.0), (3.0, 18.0)], true);
                for x in [9.5, 16.0, 22.5] {
                    line(&[(x, 13.0), (x, 18.0)], false);
                }
                line(&[(8.0, 18.0), (5.0, 28.0)], false);
                line(&[(24.0, 18.0), (27.0, 28.0)], false);
            }
        }
    }
}

/// one piano in the row
#[derive(Default)]
struct Card<'a> {
    /// none for the way to add one
    build: Option<Build>,
    name: &'a str,
    about: &'a str,
    chosen: bool,
    icon: Option<Icon>,
    /// how much of it is here
    part: Option<f32>,
}

impl Card<'_> {
    fn draw(&self, ui: &mut Ui, rect: Rect, window: Rect) -> bool {
        let seen = rect.intersect(window);
        let Some(seen) = seen.filter(|s| s.w > 1.0) else { return false };
        let hover = if seen.contains(ui.mouse) || seen == rect { ui.hover(rect) } else { 0.0 };
        let shape = Shape::new(rect, 14.0);
        shape.fill(if self.chosen { theme().chosen } else { mix(theme().page, theme().panel, hover) });
        shape.outline(if self.chosen { 1.5 } else { 1.0 }, if self.chosen { theme().ink } else { theme().edge });
        let cy = rect.y + rect.h / 2.0;
        // one that isn't here yet is paler
        let strength = if self.build.is_some() && self.icon.is_some() { SOFT } else { 1.0 };
        let mut left = rect.x + 16.0;
        match self.build {
            Some(build) => build.draw(left + 15.0, cy, 30.0, ui.ink(strength)),
            None => draw_icon(Icon::Plus, left + 15.0, cy, 20.0, ui.ink(SOFT + (1.0 - SOFT) * hover)),
        }
        left += 43.0;
        let icon = self.icon.filter(|_| self.build.is_some());
        let room = rect.x + rect.w - left - if icon.is_some() { 40.0 } else { 14.0 };
        ui.text(&ui.fonts.fit(self.name, 14.0, Weight::Semi, room), left, cy - 3.0, 14.0, Weight::Semi, 1.0);
        ui.text(&ui.fonts.fit(self.about, 12.5, Weight::Regular, room), left, cy + 15.0, 12.5, Weight::Regular, SOFT);
        if let Some(icon) = icon {
            draw_icon(icon, rect.x + rect.w - 23.0, cy, 16.0, ui.ink(SOFT + (1.0 - SOFT) * hover));
        }
        if let Some(part) = self.part {
            let track = Rect::new(left, rect.y + rect.h - 9.0, rect.x + rect.w - left - 14.0, 3.0);
            fill(track.x, track.y, track.w, track.h, 1.5, theme().edge);
            fill(track.x, track.y, (track.w * part).max(3.0), track.h, 1.5, ui.ink(1.0));
        }
        seen.contains(ui.mouse) && ui.clicked(rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piano_is_known_by_its_name() {
        assert_eq!(Build::of("[GD] Steinway Model D274"), Build::Grand);
        assert_eq!(Build::of("Kawai Upright Acoustic upright piano"), Build::Upright);
        assert_eq!(Build::of("Electric Piano Made by a synthesizer"), Build::Electric);
    }
}
