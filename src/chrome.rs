//! The chrome: transport bar, header, settings drawer, and the fade logic
//! that lets everything dissolve while the music plays.
//!
//! Calm and uncluttered — controls appear when the mouse stirs and melt away
//! a few breaths after it rests.

use std::collections::HashMap;

use macroquad::prelude::*;

use crate::app::App;
use crate::registry::{ProcKind, WallpaperSource};
use crate::render::piano::PianoLayout;
use crate::render::sheet::SheetLayout;
use crate::render::shapes::{draw_rounded_rect, draw_rounded_rect_line};
use crate::settings::{AirEffect, NoteEffect, NoteStyle};
use crate::ui::{self, Ui};

pub struct Chrome {
    pub settings_open: bool,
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
        if self.settings_open || self.scrubbing.is_some() || !app.is_playing() || idle < 2.6 {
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
        let cx_home = sw - pad - r * 8.2;

        if ui::icon_button(ui, cx_home, row_cy, r, |ui, cx, cy, r, color| ui::icon_home(ui, cx, cy, r, color)) {
            app.go_home();
            return;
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
