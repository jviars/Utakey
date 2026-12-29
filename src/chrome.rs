//! The chrome: transport bar, header, settings drawer, and the fade logic
//! that lets everything dissolve while the music plays.
//!
//! Calm and uncluttered — controls appear when the mouse stirs and melt away
//! a few breaths after it rests.

use std::collections::HashMap;

use macroquad::prelude::*;

use crate::app::App;
use crate::input::InputHub;
use crate::labels::LabelKind;
use crate::lights::KeyLights;
use crate::practice::{HandChoice, PracticeMode};
use crate::registry::{ProcKind, WallpaperSource};
use crate::render::piano::PianoLayout;
use crate::render::sheet::SheetLayout;
use crate::render::shapes::{draw_rounded_rect, draw_rounded_rect_line};
use crate::settings::{AirEffect, NoteEffect, NoteStyle};
use crate::ui::{self, Ui};

pub struct Chrome {
    pub settings_open: bool,
    pub practice_open: bool,
    practice_anim: f32,
    practice_scroll: f32,
    drawer_anim: f32,
    last_activity: f32,
    time: f32,
    alpha: f32,
    scrubbing: Option<f32>,
    last_seek: f32,
    prev_mouse: Vec2,
    thumbs: HashMap<String, Texture2D>,
    drawer_scroll: f32,
    settings_dirty: bool,
}

impl Chrome {
    pub fn new() -> Self {
        Chrome {
            settings_open: false,
            practice_open: false,
            practice_anim: 0.0,
            practice_scroll: 0.0,
            drawer_anim: 0.0,
            last_activity: 0.0,
            time: 0.0,
            alpha: 1.0,
            scrubbing: None,
            last_seek: 0.0,
            prev_mouse: vec2(-1.0, -1.0),
            thumbs: HashMap::new(),
            drawer_scroll: 0.0,
            settings_dirty: false,
        }
    }

    /// jump the drawer animation to its end — for the screenshot harness
    pub fn drawer_snap(&mut self) {
        self.drawer_anim = 1.0;
        self.practice_anim = 1.0;
    }

    /// where the scene should render: the dragged position mid-scrub,
    /// otherwise the audio clock
    pub fn scene_position(&self, app: &App) -> f32 {
        self.scrubbing.unwrap_or_else(|| app.position())
    }

    fn fmt_time(t: f32) -> String {
        let t = t.max(0.0) as u32;
        format!("{}:{:02}", t / 60, t % 60)
    }

    /// fade target: visible when paused, when the mouse is awake, while
    /// scrubbing, and whenever the drawer is open
    fn target_alpha(&self, app: &App) -> f32 {
        let idle = self.time - self.last_activity;
        if self.settings_open || self.practice_open || self.scrubbing.is_some() || !app.is_playing() || idle < 2.6 {
            1.0
        } else {
            0.0
        }
    }

    /// input, layout and painting of everything that is not the scene itself.
    /// returns the playback position the scene should render at — which, mid
    /// scrub, is the dragged position rather than the audio clock
    pub fn update_and_draw(&mut self, app: &mut App, ui: &mut Ui, piano: &PianoLayout, sw: f32, sh: f32) -> f32 {
        let dt = get_frame_time().min(0.05);
        self.time += dt;

        // mouse activity wakes the chrome
        let moved = (ui.mouse - self.prev_mouse).length() > 0.75;
        self.prev_mouse = ui.mouse;
        if moved || ui.mouse_pressed {
            self.last_activity = self.time;
        }

        let target = self.target_alpha(app);
        let speed = if target > self.alpha { 8.0 } else { 1.6 };
        self.alpha += (target - self.alpha) * (speed * dt).min(1.0);
        ui.alpha = self.alpha;

        self.drawer_anim += ((if self.settings_open { 1.0 } else { 0.0 }) - self.drawer_anim) * (10.0 * dt).min(1.0);
        self.practice_anim += ((if self.practice_open { 1.0 } else { 0.0 }) - self.practice_anim) * (10.0 * dt).min(1.0);

        // transport bar
        let pos = self.draw_transport(app, ui, piano, sw, sh);

        // header: title bottom-left, buttons bottom-right, on the transport row
        if self.alpha > 0.02 {
            self.draw_header(app, ui, piano, sw, sh);
        }

        // settings drawer
        if self.drawer_anim > 0.01 {
            self.draw_drawer(app, ui, sw, sh);
        }

        // practice drawer, from the left
        if self.practice_anim > 0.01 {
            self.draw_practice_drawer(app, ui, sw, sh);
        }

        // the results card, when a judged pass has just finished
        if app.results.is_some() {
            self.draw_results(app, ui, sw, sh);
        }

        // click-to-jump on the sheet music — only when nothing else took the click
        if ui.mouse_pressed && !ui.click_used && app.settings.sheet_music && self.drawer_anim < 0.3 {
            if let Some(sheet) = &app.sheet {
                let sl = SheetLayout::new(sw, sh, true, sheet.eng.staff_mean_pitch.len());
                if ui.mouse.y < sl.strip_h {
                    if let Some(t) = sheet.time_at(&sl, ui.mouse.x) {
                        app.seek(t);
                        ui.consume();
                    }
                }
            }
        }

        // persist settings shortly after the last change
        if self.settings_dirty && !ui.mouse_down {
            app.settings.save();
            self.settings_dirty = false;
        }

        pos
    }

    /// play/pause, progress slider, times — bottom centre over the keys
    fn draw_transport(&mut self, app: &mut App, ui: &mut Ui, piano: &PianoLayout, sw: f32, _sh: f32) -> f32 {
        if self.alpha < 0.02 {
            return app.position();
        }
        let duration = app.song.score.duration;
        let position = self.scrubbing.unwrap_or_else(|| app.position());

        let bar_w = (sw * 0.44).min(560.0);
        let bar_h = 30.0;
        let bx = (sw - bar_w) / 2.0;
        let by = piano.top - bar_h - 18.0;

        // soft backing pill
        draw_rounded_rect(bx - 46.0, by - 8.0, bar_w + 92.0, bar_h + 16.0, (bar_h + 16.0) / 2.0, Color::new(0.015, 0.025, 0.022, 0.42 * self.alpha));

        // play/pause
        let btn_r = 15.0;
        let cx = bx - 22.0;
        let cy = by + bar_h / 2.0;
        let playing = app.is_playing();
        let clicked = ui::icon_button(ui, cx, cy, btn_r, |ui, cx, cy, r, color| {
            if playing {
                ui::icon_pause(ui, cx, cy, r, color);
            } else {
                ui::icon_play(ui, cx, cy, r, color);
            }
        });
        if clicked {
            app.toggle_play();
        }

        // times
        let ts = 12u16;
        let time_col = ui.ink(0.62);
        let now = Self::fmt_time(position);
        let end = Self::fmt_time(duration);
        ui::text(ui, &now, bx + 6.0, cy + ts as f32 * 0.36, ts, &ui.fonts.inter.clone(), time_col);
        let ew = ui::measure(ui, &end, ts, &ui.fonts.inter);
        ui::text(ui, &end, bx + bar_w - ew - 6.0, cy + ts as f32 * 0.36, ts, &ui.fonts.inter.clone(), time_col);

        // the slider, inset so the time labels sit inside the pill
        let sx = bx + 52.0;
        let sw2 = bar_w - 104.0;
        let rect = Rect::new(sx, by + 4.0, sw2, bar_h - 8.0);
        let frac = if duration > 0.0 { position / duration } else { 0.0 };

        // the loop region shades the timeline; bookmarks are small ticks
        if duration > 1.0 {
            if let Some((la, lb)) = app.loop_region() {
                let lx0 = rect.x + rect.w * (la / duration).clamp(0.0, 1.0);
                let lx1 = rect.x + rect.w * (lb / duration).clamp(0.0, 1.0);
                draw_rounded_rect(lx0, rect.y - 2.0, (lx1 - lx0).max(2.0), rect.h + 4.0, 4.0, Color::new(0.90, 0.74, 0.33, 0.16 * self.alpha));
                draw_rectangle(lx0, rect.y - 2.0, 1.5, rect.h + 4.0, Color::new(0.90, 0.74, 0.33, 0.6 * self.alpha));
                draw_rectangle(lx1 - 1.5, rect.y - 2.0, 1.5, rect.h + 4.0, Color::new(0.90, 0.74, 0.33, 0.6 * self.alpha));
            }
            if let Some(piece) = app.library.piece(&app.song.piece_id) {
                for mark in &piece.bookmarks {
                    let mx = rect.x + rect.w * (mark / duration).clamp(0.0, 1.0);
                    draw_rectangle(mx - 1.0, rect.y - 3.0, 2.0, 5.0, Color::new(0.93, 0.90, 0.82, 0.55 * self.alpha));
                }
            }
        }
        if let Some(v) = ui::slider(ui, ui::hash_id("transport"), rect, frac) {
            let t = v * duration;
            self.scrubbing = Some(t);
            // audio follows the drag, throttled
            if self.time - self.last_seek > 0.09 {
                app.seek(t);
                self.last_seek = self.time;
            }
        } else if let Some(t) = self.scrubbing {
            if !ui.mouse_down {
                app.seek(t);
                self.scrubbing = None;
            }
        }

        position
    }

    /// song title bottom-left, control buttons bottom-right — both level with
    /// the transport so the sheet music strip owns the top undisturbed
    fn draw_header(&mut self, app: &mut App, ui: &mut Ui, piano: &PianoLayout, sw: f32, _sh: f32) {
        let pad = sw * 0.028;
        let row_cy = piano.top - 18.0 - 15.0;

        // title in Cormorant, the composer trailing it in small quiet type
        let title_size = 22u16;
        let sub_size = 12u16;
        let corm = ui.fonts.cormorant.clone();
        ui::text(ui, &app.song.title, pad, row_cy + title_size as f32 * 0.36, title_size, &corm, ui.ink(0.85));
        let tw = ui::measure(ui, &app.song.title, title_size, &corm);
        ui::text(ui, &app.song.subtitle, pad + tw + 10.0, row_cy + title_size as f32 * 0.36, sub_size, &ui.fonts.inter_light.clone(), ui.ink(0.48));

        // buttons, bottom right
        let r = 14.0;
        let cx_gear = sw - pad - r;
        let cx_notes = sw - pad - r * 3.4;
        let cx_open = sw - pad - r * 5.8;
        let cx_practice = sw - pad - r * 8.2;
        let cx_home = sw - pad - r * 10.6;

        if ui::icon_button(ui, cx_home, row_cy, r, |ui, cx, cy, r, color| ui::icon_home(ui, cx, cy, r, color)) {
            app.go_home();
            return;
        }

        if ui::icon_button(ui, cx_practice, row_cy, r, |ui, cx, cy, r, color| ui::icon_practice(ui, cx, cy, r, color)) {
            self.practice_open = !self.practice_open;
            if self.practice_open {
                self.settings_open = false;
            }
        }
        if app.settings.practice_mode != PracticeMode::Watch {
            draw_circle(cx_practice + r * 0.75, row_cy + r * 0.75, 2.0, ui.ink(0.8));
        }

        if ui::icon_button(ui, cx_open, row_cy, r, |ui, cx, cy, r, color| ui::icon_folder(ui, cx, cy, r, color)) {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("midi music", &["mid", "midi"])
                .pick_file()
            {
                app.load_midi_file(&path);
            }
        }

        let notes_on = app.settings.sheet_music;
        if ui::icon_button(ui, cx_notes, row_cy, r, |ui, cx, cy, r, color| ui::icon_notes(ui, cx, cy, r, color)) {
            app.settings.sheet_music = !app.settings.sheet_music;
            self.settings_dirty = true;
        }
        if notes_on {
            draw_circle(cx_notes + r * 0.75, row_cy + r * 0.75, 2.0, ui.ink(0.8));
        }
        if ui::icon_button(ui, cx_gear, row_cy, r, |ui, cx, cy, r, color| ui::icon_gear(ui, cx, cy, r, color)) {
            self.settings_open = !self.settings_open;
        }
    }

    fn thumb(&mut self, id: &str, kind: ProcKind) -> &Texture2D {
        if !self.thumbs.contains_key(id) {
            let img = crate::render::wallpaper::generate_sized(kind, 0.0, 132, 76);
            let tex = Texture2D::from_image(&img);
            tex.set_filter(FilterMode::Linear);
            self.thumbs.insert(id.to_string(), tex);
        }
        self.thumbs.get(id).unwrap()
    }

    /// thumbnail for a picture-file wallpaper — the user's own or an extension's
    fn file_thumb(&mut self, id: &str, path: &std::path::Path) -> Option<&Texture2D> {
        if !self.thumbs.contains_key(id) {
            let img = ::image::open(path).ok()?.to_rgba8();
            let small = ::image::imageops::resize(&img, 132, 76, ::image::imageops::FilterType::Triangle);
            let mut mimg = Image::gen_image_color(132, 76, BLACK);
            mimg.bytes.copy_from_slice(&small);
            crate::render::wallpaper::round_thumb_corners(&mut mimg, 6.0);
            let tex = Texture2D::from_image(&mimg);
            tex.set_filter(FilterMode::Linear);
            self.thumbs.insert(id.to_string(), tex);
        }
        self.thumbs.get(id)
    }

    /// the settings drawer sliding in from the right
    fn draw_drawer(&mut self, app: &mut App, ui: &mut Ui, sw: f32, sh: f32) {
        let w = (sw * 0.30).clamp(300.0, 360.0);
        let x = sw - w * self.drawer_anim;
        let a = self.drawer_anim;

        // panel
        draw_rounded_rect(x - 12.0, 0.0, w + 12.0, sh, 18.0, Color::new(0.016, 0.028, 0.024, 0.94 * a));
        draw_rounded_rect_line(x - 12.0, 0.0, w + 12.0, sh, 18.0, 1.0, Color::new(1.0, 1.0, 1.0, 0.07 * a));

        // the drawer has its own full-alpha ink — it only exists while open
        let saved_alpha = ui.alpha;
        ui.alpha = a;
        ui.click_used = true; // the drawer swallows clicks behind it
        if ui.mouse_pressed && ui.mouse.x < x {
            // a click outside closes the drawer
            self.settings_open = false;
        }

        let pad = 26.0;
        let mut y = 40.0 + self.drawer_scroll;
        let lx = x + pad;
        let lw = w - pad * 2.0;

        let heading = 13u16;
        let ink_head = Color::new(0.93, 0.90, 0.82, 0.55 * a);
        let ink = Color::new(0.93, 0.90, 0.82, 0.85 * a);

        // scrolling inside the drawer
        let over_drawer = ui.mouse.x > x;
        if over_drawer {
            let (_, wy) = mouse_wheel();
            if wy.abs() > 0.01 {
                self.drawer_scroll = (self.drawer_scroll + wy * 46.0).min(0.0);
            }
        }

        ui::text(ui, "Settings", lx, y, 24, &ui.fonts.cormorant.clone(), ink);
        y += 52.0;

        // ---- wallpaper ----
        ui::text(ui, "WALLPAPER", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 16.0;
        let cell_w = (lw - 12.0) / 2.0;
        let cell_h = cell_w * 0.56;
        let builtins: Vec<(String, String, ProcKind)> = app
            .registry
            .wallpapers
            .iter()
            .filter_map(|wp| match wp.source {
                WallpaperSource::Procedural(kind) => Some((wp.id.clone(), wp.name.clone(), kind)),
                WallpaperSource::ImageFile(_) => None,
            })
            .collect();
        for (i, (id, _name, kind)) in builtins.iter().enumerate() {
            let col = i % 2;
            let row = i / 2;
            let cx = lx + col as f32 * (cell_w + 12.0);
            let cy = y + row as f32 * (cell_h + 12.0);
            if cy > sh - cell_h || cy < 60.0 {
                continue;
            }
            let tex = self.thumb(id, *kind).clone();
            let selected = app.settings.wallpaper_id == *id;
            let rect = Rect::new(cx, cy, cell_w, cell_h);
            let hover = ui.hovering(rect);
            draw_texture_ex(&tex, cx, cy, Color::new(1.0, 1.0, 1.0, a), DrawTextureParams { dest_size: Some(vec2(cell_w, cell_h)), ..Default::default() });
            let line_col = if selected {
                Color::new(0.93, 0.90, 0.82, 0.9 * a)
            } else if hover {
                Color::new(1.0, 1.0, 1.0, 0.4 * a)
            } else {
                Color::new(1.0, 1.0, 1.0, 0.10 * a)
            };
            draw_rounded_rect_line(cx, cy, cell_w, cell_h, 7.0, if selected { 2.0 } else { 1.0 }, line_col);
            if hover && ui.mouse_pressed {
                app.settings.wallpaper_id = id.clone();
                app.invalidate_wallpaper();
                self.settings_dirty = true;
                ui.mouse_pressed = false;
            }
        }
        y += (builtins.len() as f32 / 2.0).ceil() * (cell_h + 12.0) + 6.0;

        // your own picture
        let btn = Rect::new(lx, y, lw, 34.0);
        if ui::button(ui, btn, "Your picture…", 14) {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("pictures", &["png", "jpg", "jpeg"])
                .pick_file()
            {
                let id = format!("user.{}", path.file_name().unwrap_or_default().to_string_lossy());
                if app.registry.wallpaper(&id).is_none() {
                    app.registry.wallpapers.push(crate::registry::WallpaperDef {
                        id: id.clone(),
                        name: "Your picture".into(),
                        source: WallpaperSource::ImageFile(path),
                        origin: "user".into(),
                    });
                }
                app.settings.wallpaper_id = id;
                app.invalidate_wallpaper();
                self.settings_dirty = true;
            }
        }
        y += 42.0;

        // picture wallpapers — the user's own and any extension's
        let pictures: Vec<(String, String, std::path::PathBuf)> = app
            .registry
            .wallpapers
            .iter()
            .filter_map(|wp| match &wp.source {
                WallpaperSource::ImageFile(p) => Some((wp.id.clone(), wp.name.clone(), p.clone())),
                WallpaperSource::Procedural(_) => None,
            })
            .collect();
        for (id, name, path) in pictures {
            let rect = Rect::new(lx, y, lw, 34.0);
            let selected = app.settings.wallpaper_id == id;
            let hover = ui.hovering(rect);
            if selected {
                draw_rounded_rect(rect.x - 6.0, rect.y - 3.0, rect.w + 12.0, rect.h + 6.0, 8.0, Color::new(1.0, 1.0, 1.0, 0.10 * a));
            } else if hover {
                draw_rounded_rect(rect.x - 6.0, rect.y - 3.0, rect.w + 12.0, rect.h + 6.0, 8.0, Color::new(1.0, 1.0, 1.0, 0.05 * a));
            }
            if let Some(tex) = self.file_thumb(&id, &path).cloned() {
                draw_texture_ex(&tex, rect.x, rect.y, Color::new(1.0, 1.0, 1.0, a), DrawTextureParams { dest_size: Some(vec2(56.0, 32.0)), ..Default::default() });
            }
            ui::text(ui, &name, rect.x + 66.0, rect.y + rect.h / 2.0 + 5.0, 13, &ui.fonts.inter.clone(), ink);
            if hover && ui.mouse_pressed {
                app.settings.wallpaper_id = id;
                app.invalidate_wallpaper();
                self.settings_dirty = true;
                ui.mouse_pressed = false;
            }
            y += 40.0;
        }
        y += 12.0;

        // ---- shading ----
        ui::text(ui, "SHADING", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 14.0;
        y = self.slider_row(ui, y, lx, lw, "Darken", app.settings.darken, |v, app: &mut App| {
            app.settings.darken = v;
        }, app);
        y = self.slider_row(ui, y, lx, lw, "Blur", app.settings.blur, |v, app: &mut App| {
            if (app.settings.blur - v).abs() > 0.001 {
                app.settings.blur = v;
                app.invalidate_wallpaper();
            }
        }, app);
        y += 12.0;

        // ---- notes ----
        ui::text(ui, "NOTES", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 12.0;
        let style_idx = match app.settings.note_style {
            NoteStyle::Solid => 0,
            NoteStyle::Shaded => 1,
            NoteStyle::Glass => 2,
        };
        if let Some(i) = ui::segmented(ui, Rect::new(lx, y, lw, 30.0), &["Solid", "Shaded", "Glass"], style_idx) {
            app.settings.note_style = [NoteStyle::Solid, NoteStyle::Shaded, NoteStyle::Glass][i];
            self.settings_dirty = true;
        }
        y += 42.0;

        // colour pairs as swatch rows
        ui::text(ui, "COLOUR", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 12.0;
        let pairs: Vec<(String, String, [f32; 3], [f32; 3])> = app
            .registry
            .color_pairs
            .iter()
            .map(|p| (p.id.clone(), p.name.clone(), p.pair.left, p.pair.right))
            .collect();
        for (id, _name, left, right) in pairs {
            let rect = Rect::new(lx, y, lw, 30.0);
            let selected = app.settings.color_pair_id == id;
            let hover = ui.hovering(rect);
            if selected {
                draw_rounded_rect(rect.x - 6.0, rect.y - 2.0, rect.w + 12.0, rect.h + 4.0, 8.0, Color::new(1.0, 1.0, 1.0, 0.09 * a));
            } else if hover {
                draw_rounded_rect(rect.x - 6.0, rect.y - 2.0, rect.w + 12.0, rect.h + 4.0, 8.0, Color::new(1.0, 1.0, 1.0, 0.05 * a));
            }
            // the two colours as a pair of rounded gems
            let gem_w = 34.0;
            draw_rounded_rect(rect.x, rect.y + 4.0, gem_w, rect.h - 8.0, 5.0, Color::new(left[0], left[1], left[2], a));
            draw_rounded_rect(rect.x + gem_w + 6.0, rect.y + 4.0, gem_w, rect.h - 8.0, 5.0, Color::new(right[0], right[1], right[2], a));
            ui::text(ui, &_name, rect.x + gem_w * 2.0 + 20.0, rect.y + rect.h / 2.0 + 5.0, 13, &ui.fonts.inter.clone(), ink);
            if hover && ui.mouse_pressed {
                app.settings.color_pair_id = id;
                self.settings_dirty = true;
                ui.mouse_pressed = false;
            }
            y += 34.0;
        }
        y += 12.0;

        // ---- effects ----
        ui::text(ui, "NOTE EFFECTS", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 12.0;
        let ne_idx = match app.settings.note_effect {
            NoteEffect::None => 0,
            NoteEffect::Ripples => 1,
            NoteEffect::Petals => 2,
            NoteEffect::Dust => 3,
        };
        if let Some(i) = ui::segmented(ui, Rect::new(lx, y, lw, 30.0), &["None", "Ripples", "Petals", "Dust"], ne_idx) {
            app.settings.note_effect = [NoteEffect::None, NoteEffect::Ripples, NoteEffect::Petals, NoteEffect::Dust][i];
            self.settings_dirty = true;
        }
        y += 42.0;
        ui::text(ui, "IN THE AIR", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 12.0;
        let ae_idx = match app.settings.air_effect {
            AirEffect::None => 0,
            AirEffect::Mist => 1,
            AirEffect::Rain => 2,
            AirEffect::Snow => 3,
        };
        if let Some(i) = ui::segmented(ui, Rect::new(lx, y, lw, 30.0), &["None", "Mist", "Rain", "Snow"], ae_idx) {
            app.settings.air_effect = [AirEffect::None, AirEffect::Mist, AirEffect::Rain, AirEffect::Snow][i];
            self.settings_dirty = true;
        }
        y += 44.0;

        // ---- hands ----
        ui::text(ui, "HANDS", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 10.0;
        ui::text(ui, "Left", lx, y + 20.0, 14, &ui.fonts.inter.clone(), ink);
        if ui::toggle(ui, Rect::new(lx + lw - 44.0, y, 44.0, 24.0), app.settings.left_hand) {
            app.settings.left_hand = !app.settings.left_hand;
            self.settings_dirty = true;
        }
        y += 36.0;
        ui::text(ui, "Right", lx, y + 20.0, 14, &ui.fonts.inter.clone(), ink);
        if ui::toggle(ui, Rect::new(lx + lw - 44.0, y, 44.0, 24.0), app.settings.right_hand) {
            app.settings.right_hand = !app.settings.right_hand;
            self.settings_dirty = true;
        }
        y += 44.0;

        // ---- volume ----
        ui::text(ui, "VOLUME", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 14.0;
        y = self.slider_row(ui, y, lx, lw, "", app.settings.volume, |v, app: &mut App| {
            app.settings.volume = v;
            app.audio.set_volume(v);
        }, app);

        // clamp the scroll so the content can't fly away
        let content_h = y - self.drawer_scroll + 30.0;
        let min_scroll = (sh - content_h).min(0.0);
        self.drawer_scroll = self.drawer_scroll.clamp(min_scroll, 0.0);

        ui.alpha = saved_alpha;
    }

    /// the practice drawer sliding in from the left: how you practise,
    /// what helps you, what your playing is written in
    fn draw_practice_drawer(&mut self, app: &mut App, ui: &mut Ui, sw: f32, sh: f32) {
        let w = (sw * 0.30).clamp(300.0, 360.0);
        let a = self.practice_anim;
        let x = -w * (1.0 - a) - 12.0;
        let right = x + w + 12.0;

        draw_rounded_rect(x, 0.0, w + 12.0, sh, 18.0, Color::new(0.016, 0.028, 0.024, 0.94 * a));
        draw_rounded_rect_line(x, 0.0, w + 12.0, sh, 18.0, 1.0, Color::new(1.0, 1.0, 1.0, 0.07 * a));

        let saved_alpha = ui.alpha;
        ui.alpha = a;
        if ui.mouse_pressed && ui.mouse.x > right {
            self.practice_open = false;
        }
        // clicks inside the drawer never reach the scene
        if ui.mouse.x <= right {
            ui.click_used = true;
        }

        let pad = 26.0;
        let mut y = 40.0 + self.practice_scroll;
        let lx = x + pad;
        let lw = w - pad * 2.0;
        let heading = 13u16;
        let ink_head = Color::new(0.93, 0.90, 0.82, 0.55 * a);
        let ink = Color::new(0.93, 0.90, 0.82, 0.85 * a);
        let ink_dim = Color::new(0.93, 0.90, 0.82, 0.5 * a);

        if ui.mouse.x < right {
            let (_, wy) = mouse_wheel();
            if wy.abs() > 0.01 {
                self.practice_scroll = (self.practice_scroll + wy * 46.0).min(0.0);
            }
        }

        ui::text(ui, "Practice", lx, y, 24, &ui.fonts.cormorant.clone(), ink);
        y += 50.0;

        // ---- the mode ----
        ui::text(ui, "MODE", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 12.0;
        let modes = [PracticeMode::Watch, PracticeMode::Melody, PracticeMode::Rhythm, PracticeMode::Recital];
        let labels = ["Watch", "Melody", "Rhythm", "Recital"];
        let current = modes.iter().position(|m| *m == app.settings.practice_mode).unwrap_or(0);
        if let Some(i) = ui::segmented(ui, Rect::new(lx, y, lw, 30.0), &labels, current) {
            app.settings.practice_mode = modes[i];
            if modes[i] == PracticeMode::Recital && app.settings.tempo != 1.0 {
                app.settings.tempo = 1.0;
            }
            app.apply_practice_setup();
            self.settings_dirty = true;
        }
        y += 40.0;
        let hint = match app.settings.practice_mode {
            PracticeMode::Watch => "The music plays itself.",
            PracticeMode::Melody => "The music waits for your notes.",
            PracticeMode::Rhythm => "Play along; your timing is scored.",
            PracticeMode::Recital => "The full piece, fully scored.",
        };
        ui::text(ui, hint, lx, y + 12.0, 12, &ui.fonts.inter_light.clone(), ink_dim);
        y += 28.0;

        // ---- your hands ----
        ui::text(ui, "YOU PLAY", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 12.0;
        let hands = [HandChoice::Both, HandChoice::Left, HandChoice::Right];
        let hlabels = ["Both hands", "Left", "Right"];
        let hcur = hands.iter().position(|h| *h == app.settings.hand_choice).unwrap_or(0);
        if let Some(i) = ui::segmented(ui, Rect::new(lx, y, lw, 30.0), &hlabels, hcur) {
            app.settings.hand_choice = hands[i];
            app.apply_practice_setup();
            self.settings_dirty = true;
        }
        y += 44.0;

        // ---- tempo ----
        ui::text(ui, "TEMPO", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 6.0;
        let pct = format!("{}%", (app.settings.tempo * 100.0).round() as u32);
        ui::text(ui, &pct, lx, y + 20.0, 13, &ui.fonts.inter.clone(), ink);
        let sx = lx + 56.0;
        // the slider spans a quarter speed to half again
        let frac = (app.settings.tempo - 0.25) / 1.25;
        if let Some(v) = ui::slider(ui, ui::hash_id("tempo"), Rect::new(sx, y + 4.0, lw - 56.0, 20.0), frac) {
            app.settings.tempo = (0.25 + v * 1.25).clamp(0.25, 1.5);
            app.audio.set_tempo(app.settings.tempo);
            self.settings_dirty = true;
        }
        y += 40.0;

        // ---- metronome & virtual piano ----
        ui::text(ui, "Metronome", lx, y + 20.0, 14, &ui.fonts.inter.clone(), ink);
        if ui::toggle(ui, Rect::new(lx + lw - 44.0, y, 44.0, 24.0), app.settings.metronome) {
            app.settings.metronome = !app.settings.metronome;
            app.audio.set_metronome(app.settings.metronome);
            self.settings_dirty = true;
        }
        y += 36.0;
        ui::text(ui, "Typing keys play", lx, y + 20.0, 14, &ui.fonts.inter.clone(), ink);
        if ui::toggle(ui, Rect::new(lx + lw - 44.0, y, 44.0, 24.0), app.settings.virtual_piano) {
            app.settings.virtual_piano = !app.settings.virtual_piano;
            self.settings_dirty = true;
        }
        y += 32.0;
        if app.settings.virtual_piano {
            ui::text(ui, "Z X C… the low octave, Q W E… above. , . shift octaves.", lx, y + 12.0, 11, &ui.fonts.inter_light.clone(), ink_dim);
            y += 20.0;
        }
        y += 12.0;

        // ---- the loop ----
        ui::text(ui, "LOOP", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 12.0;
        let region = app.loop_region();
        let pos = app.position();
        let loop_text = match region {
            Some((la, lb)) => format!("{:.1}s to {:.1}s", la, lb),
            None => "No loop set".to_string(),
        };
        ui::text(ui, &loop_text, lx, y + 18.0, 12, &ui.fonts.inter.clone(), ink_dim);
        y += 26.0;
        let bw = (lw - 16.0) / 3.0;
        if ui::button(ui, Rect::new(lx, y, bw, 28.0), "Start here", 12) {
            let end = region.map(|(_, b)| b).unwrap_or((pos + 8.0).min(app.song.score.duration));
            let start = pos.min(end - 0.5);
            app.set_loop_region(Some((start, end.max(start + 0.5))));
        }
        if ui::button(ui, Rect::new(lx + bw + 8.0, y, bw, 28.0), "End here", 12) {
            if let Some((la, _)) = region {
                if pos > la + 0.5 {
                    app.set_loop_region(Some((la, pos)));
                }
            } else {
                app.set_loop_region(Some(((pos - 8.0).max(0.0), pos.max(0.5))));
            }
        }
        if ui::button(ui, Rect::new(lx + (bw + 8.0) * 2.0, y, bw, 28.0), "Clear", 12) {
            app.set_loop_region(None);
        }
        y += 40.0;
        ui::text(ui, "Turn around after mistakes", lx, y + 18.0, 12, &ui.fonts.inter.clone(), ink_dim);
        y += 22.0;
        let err_opts = ["Never", "3", "5", "10"];
        let err_vals = [0u32, 3, 5, 10];
        let ecur = err_vals.iter().position(|v| *v == app.settings.max_loop_errors).unwrap_or(0);
        if let Some(i) = ui::segmented(ui, Rect::new(lx, y, lw, 26.0), &err_opts, ecur) {
            app.settings.max_loop_errors = err_vals[i];
            app.practice.max_loop_errors = err_vals[i];
            self.settings_dirty = true;
        }
        y += 40.0;

        // ---- bookmarks ----
        ui::text(ui, "BOOKMARKS", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 12.0;
        if ui::button(ui, Rect::new(lx, y, lw, 28.0), "Mark this moment", 12) {
            let at = app.position();
            let id = app.song.piece_id.clone();
            app.library.add_bookmark(&id, at);
            app.library.save();
        }
        y += 36.0;
        let marks: Vec<f32> = app.library.piece(&app.song.piece_id).map(|p| p.bookmarks.clone()).unwrap_or_default();
        for mark in marks.iter().copied() {
            let rect = Rect::new(lx, y, lw, 26.0);
            let hover = ui.hovering(rect);
            if hover {
                draw_rounded_rect(rect.x - 5.0, rect.y - 2.0, rect.w + 10.0, rect.h + 4.0, 6.0, Color::new(1.0, 1.0, 1.0, 0.05 * a));
            }
            let mins = mark as u32 / 60;
            let secs = mark as u32 % 60;
            ui::text(ui, &format!("{}:{:02}", mins, secs), rect.x + 6.0, y + 18.0, 13, &ui.fonts.inter.clone(), ink);
            // the small x at the row's end removes the mark
            let xr = Rect::new(rect.x + rect.w - 26.0, y, 26.0, 26.0);
            let xhover = ui.hovering(xr);
            ui::text(ui, "×", xr.x + 7.0, y + 19.0, 14, &ui.fonts.inter.clone(), if xhover { ink } else { ink_dim });
            if ui.mouse_pressed {
                if xhover {
                    let id = app.song.piece_id.clone();
                    app.library.remove_bookmark(&id, mark);
                    app.library.save();
                    ui.mouse_pressed = false;
                } else if hover {
                    app.practice_seek(mark);
                    ui.mouse_pressed = false;
                }
            }
            y += 28.0;
        }
        y += 14.0;

        // ---- labels ----
        ui::text(ui, "WRITTEN ON THE NOTES", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 12.0;
        let kinds = LabelKind::note_choices();
        let half = (lw - 8.0) / 2.0;
        for (i, kind) in kinds.iter().enumerate() {
            let col = i % 2;
            let row = i / 2;
            let rect = Rect::new(lx + col as f32 * (half + 8.0), y + row as f32 * 32.0, half, 28.0);
            let selected = app.settings.note_labels == *kind;
            let hover = ui.hovering(rect);
            if selected {
                draw_rounded_rect(rect.x, rect.y, rect.w, rect.h, 7.0, Color::new(1.0, 1.0, 1.0, 0.12 * a));
            } else if hover {
                draw_rounded_rect(rect.x, rect.y, rect.w, rect.h, 7.0, Color::new(1.0, 1.0, 1.0, 0.05 * a));
            }
            draw_rounded_rect_line(rect.x, rect.y, rect.w, rect.h, 7.0, 1.0, Color::new(1.0, 1.0, 1.0, if selected { 0.3 * a } else { 0.1 * a }));
            ui::text(ui, kind.name(), rect.x + 9.0, rect.y + 18.0, 12, &ui.fonts.inter.clone(), if selected { ink } else { ink_dim });
            if hover && ui.mouse_pressed {
                app.settings.note_labels = *kind;
                self.settings_dirty = true;
                ui.mouse_pressed = false;
            }
        }
        y += ((kinds.len() as f32) / 2.0).ceil() * 32.0 + 12.0;

        ui::text(ui, "WRITTEN ON THE KEYS", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 12.0;
        let kkinds = LabelKind::key_choices();
        for (i, kind) in kkinds.iter().enumerate() {
            let col = i % 2;
            let row = i / 2;
            let rect = Rect::new(lx + col as f32 * (half + 8.0), y + row as f32 * 32.0, half, 28.0);
            let selected = app.settings.key_labels == *kind;
            let hover = ui.hovering(rect);
            if selected {
                draw_rounded_rect(rect.x, rect.y, rect.w, rect.h, 7.0, Color::new(1.0, 1.0, 1.0, 0.12 * a));
            } else if hover {
                draw_rounded_rect(rect.x, rect.y, rect.w, rect.h, 7.0, Color::new(1.0, 1.0, 1.0, 0.05 * a));
            }
            draw_rounded_rect_line(rect.x, rect.y, rect.w, rect.h, 7.0, 1.0, Color::new(1.0, 1.0, 1.0, if selected { 0.3 * a } else { 0.1 * a }));
            ui::text(ui, kind.name(), rect.x + 9.0, rect.y + 18.0, 12, &ui.fonts.inter.clone(), if selected { ink } else { ink_dim });
            if hover && ui.mouse_pressed {
                app.settings.key_labels = *kind;
                self.settings_dirty = true;
                ui.mouse_pressed = false;
            }
        }
        y += ((kkinds.len() as f32) / 2.0).ceil() * 32.0 + 14.0;

        // ---- devices ----
        ui::text(ui, "PIANO INPUT", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 12.0;
        let devices = InputHub::devices();
        if devices.is_empty() {
            ui::text(ui, "No piano found — typing keys and the mouse still play.", lx, y + 14.0, 12, &ui.fonts.inter_light.clone(), ink_dim);
            y += 24.0;
        }
        for dev in devices {
            let rect = Rect::new(lx, y, lw, 26.0);
            let connected = app.input.connected_name.as_deref() == Some(dev.name.as_str());
            let hover = ui.hovering(rect);
            if connected {
                draw_rounded_rect(rect.x - 5.0, rect.y - 2.0, rect.w + 10.0, rect.h + 4.0, 6.0, Color::new(1.0, 1.0, 1.0, 0.10 * a));
            } else if hover {
                draw_rounded_rect(rect.x - 5.0, rect.y - 2.0, rect.w + 10.0, rect.h + 4.0, 6.0, Color::new(1.0, 1.0, 1.0, 0.05 * a));
            }
            ui::text(ui, &dev.name, rect.x + 6.0, y + 18.0, 13, &ui.fonts.inter.clone(), if connected { ink } else { ink_dim });
            if hover && ui.mouse_pressed {
                match app.input.connect(Some(dev.index)) {
                    Ok(name) => {
                        app.settings.input_device = name;
                        self.settings_dirty = true;
                    }
                    Err(_) => {}
                }
                ui.mouse_pressed = false;
            }
            y += 28.0;
        }
        y += 10.0;

        ui::text(ui, "KEY LIGHTS", lx, y, heading, &ui.fonts.inter_medium.clone(), ink_head);
        y += 12.0;
        let out_devices = KeyLights::devices();
        if out_devices.is_empty() {
            ui::text(ui, "No lighted keyboard found.", lx, y + 14.0, 12, &ui.fonts.inter_light.clone(), ink_dim);
            y += 24.0;
        }
        for dev in out_devices {
            let rect = Rect::new(lx, y, lw, 26.0);
            let connected = app.lights.connected_name.as_deref() == Some(dev.name.as_str());
            let hover = ui.hovering(rect);
            if connected {
                draw_rounded_rect(rect.x - 5.0, rect.y - 2.0, rect.w + 10.0, rect.h + 4.0, 6.0, Color::new(1.0, 1.0, 1.0, 0.10 * a));
            } else if hover {
                draw_rounded_rect(rect.x - 5.0, rect.y - 2.0, rect.w + 10.0, rect.h + 4.0, 6.0, Color::new(1.0, 1.0, 1.0, 0.05 * a));
            }
            ui::text(ui, &dev.name, rect.x + 6.0, y + 18.0, 13, &ui.fonts.inter.clone(), if connected { ink } else { ink_dim });
            if hover && ui.mouse_pressed {
                let was = connected;
                if was {
                    let _ = app.lights.connect(None);
                    app.settings.output_device = None;
                } else if let Ok(name) = app.lights.connect(Some(dev.index)) {
                    app.settings.output_device = name;
                }
                self.settings_dirty = true;
                ui.mouse_pressed = false;
            }
            y += 28.0;
        }
        y += 20.0;

        let content_h = y - self.practice_scroll + 30.0;
        let min_scroll = (sh - content_h).min(0.0);
        self.practice_scroll = self.practice_scroll.clamp(min_scroll, 0.0);

        ui.alpha = saved_alpha;
    }

    /// the card a finished pass earns: the grade large, the numbers small,
    /// and a way back into the piece
    fn draw_results(&mut self, app: &mut App, ui: &mut Ui, sw: f32, sh: f32) {
        let Some((pass, mode_name)) = &app.results else { return };
        let pass = pass.clone();
        let mode_name = mode_name.clone();

        // the scene dims behind the card
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.45));

        let cw = 420.0;
        let ch = 350.0;
        let cx = (sw - cw) / 2.0;
        let cy = (sh - ch) / 2.0;
        draw_rounded_rect(cx, cy, cw, ch, 16.0, Color::new(0.03, 0.05, 0.045, 0.97));
        draw_rounded_rect_line(cx, cy, cw, ch, 16.0, 1.0, Color::new(1.0, 1.0, 1.0, 0.12));

        let saved = ui.alpha;
        ui.alpha = 1.0;

        ui::text(ui, &mode_name, cx + 34.0, cy + 46.0, 14, &ui.fonts.inter_medium.clone(), Color::new(0.93, 0.90, 0.82, 0.55));
        // the grade, large, in cormorant
        ui::text(ui, pass.grade(), cx + 34.0, cy + 128.0, 84, &ui.fonts.cormorant.clone(), Color::new(0.93, 0.90, 0.82, 0.95));

        let acc = format!("{:.0}% of your notes struck", pass.accuracy() * 100.0);
        ui::text(ui, &acc, cx + 150.0, cy + 92.0, 15, &ui.fonts.inter.clone(), Color::new(0.93, 0.90, 0.82, 0.85));
        let counts = format!("{} hit · {} missed · {} extra", pass.hits, pass.misses, pass.extras);
        ui::text(ui, &counts, cx + 150.0, cy + 116.0, 13, &ui.fonts.inter_light.clone(), Color::new(0.93, 0.90, 0.82, 0.55));
        if !pass.timing_errs.is_empty() {
            let timing = format!("timing: {:.0} ms off on average", pass.mean_abs_timing_ms());
            ui::text(ui, &timing, cx + 150.0, cy + 138.0, 13, &ui.fonts.inter_light.clone(), Color::new(0.93, 0.90, 0.82, 0.55));
        }

        // a quiet histogram of the timing errors, when there are any
        if pass.timing_errs.len() >= 4 {
            let hx = cx + 34.0;
            let hy = cy + 170.0;
            let hw = cw - 68.0;
            let hh = 56.0;
            ui::text(ui, "early ← your timing → late", hx, hy - 6.0, 11, &ui.fonts.inter_light.clone(), Color::new(0.93, 0.90, 0.82, 0.4));
            let bins = 21;
            let mut counts = [0u32; 21];
            for e in &pass.timing_errs {
                let ms = (e * 1000.0).clamp(-200.0, 200.0);
                let bin = ((ms + 200.0) / 400.0 * bins as f32) as usize;
                counts[bin.min(bins - 1)] += 1;
            }
            let max_c = *counts.iter().max().unwrap_or(&1).max(&1) as f32;
            for (i, c) in counts.iter().enumerate() {
                if *c == 0 {
                    continue;
                }
                let bx = hx + i as f32 * (hw / bins as f32);
                let bh = (*c as f32 / max_c) * hh;
                let center = (i as f32 - bins as f32 / 2.0).abs() < 2.5;
                draw_rounded_rect(
                    bx + 1.0,
                    hy + hh - bh,
                    hw / bins as f32 - 2.0,
                    bh.max(2.0),
                    2.0,
                    if center {
                        Color::new(0.90, 0.74, 0.33, 0.85)
                    } else {
                        Color::new(0.93, 0.90, 0.82, 0.35)
                    },
                );
            }
        }

        // actions
        let bw = 150.0;
        if ui::button(ui, Rect::new(cx + 34.0, cy + ch - 58.0, bw, 36.0), "Play it again", 14) {
            app.results = None;
            app.practice_seek(0.0);
            app.audio.play();
        }
        if ui::button(ui, Rect::new(cx + cw - 34.0 - bw, cy + ch - 58.0, bw, 36.0), "Done", 14) {
            app.results = None;
        }

        ui.alpha = saved;
    }

    fn slider_row(&mut self, ui: &mut Ui, y: f32, lx: f32, lw: f32, label: &str, value: f32, mut apply: impl FnMut(f32, &mut App), app: &mut App) -> f32 {
        if !label.is_empty() {
            ui::text(ui, label, lx, y + 18.0, 13, &ui.fonts.inter.clone(), Color::new(0.93, 0.90, 0.82, 0.7 * ui.alpha));
        }
        let sx = lx + 70.0;
        let rect = Rect::new(sx, y + 2.0, lw - 70.0, 20.0);
        if let Some(v) = ui::slider(ui, ui::hash_id(&format!("slider.{label}")), rect, value) {
            apply(v, app);
            self.settings_dirty = true;
        }
        y + 34.0
    }
}
