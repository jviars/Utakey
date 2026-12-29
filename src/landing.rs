//! The library: where the app opens. Your pieces, how far each one has
//! travelled, the week's practice, and a quiet way to add more music.
//!
//! The design is editorial — wide margins, light type, one accent of gold —
//! because the library is a calm room, not a cockpit.

use std::collections::HashMap;

use macroquad::prelude::*;

use crate::app::App;
use crate::library::{describe_last_played, fmt_duration, fmt_hours_minutes, PieceEntry};
use crate::midi::{read_midi, Hand, MidiOptions, Score};
use crate::registry::{ProcKind, WallpaperSource};
use crate::render::shapes::{draw_rounded_rect, draw_rounded_rect_line};
use crate::ui::{self, Ui};

pub struct Landing {
    pub search: String,
    scroll: f32,
    wp_thumbs: HashMap<String, Texture2D>,
    /// every piece's score, parsed lazily once — thumbnails and the hero read them
    scores: HashMap<String, Score>,
}

/// the deep green the whole room is painted in
fn bg_color() -> Color {
    Color::new(0.043, 0.098, 0.072, 1.0)
}

fn ink(a: f32) -> Color {
    Color::new(0.92, 0.90, 0.83, a)
}

fn gold() -> Color {
    Color::new(0.90, 0.74, 0.33, 1.0)
}

impl Landing {
    pub fn new() -> Self {
        Landing { search: String::new(), scroll: 0.0, wp_thumbs: HashMap::new(), scores: HashMap::new() }
    }

    /// a piece's score, parsed once and kept — midi files are small
    fn score_of(&mut self, entry: &PieceEntry) -> Option<&Score> {
        if !self.scores.contains_key(&entry.id) {
            let data = match &entry.path {
                None => include_bytes!("../assets/canon-mids/canon_per_3_violini_e_basso.mid").to_vec(),
                Some(p) => match std::fs::read(p) {
                    Ok(d) => d,
                    Err(_) => return None,
                },
            };
            match read_midi(&data, &MidiOptions::default()) {
                Ok(s) => {
                    self.scores.insert(entry.id.clone(), s);
                }
                Err(_) => return None,
            }
        }
        self.scores.get(&entry.id)
    }

    /// input and paint, once per frame while the library is up
    pub fn update_and_draw(&mut self, app: &mut App, ui: &mut Ui, sw: f32, sh: f32) {
        clear_background(bg_color());
        ui.alpha = 1.0;

        let pad = (sw * 0.036).clamp(28.0, 54.0);
        let now = miniquad::date::now();

        // a midi file dropped anywhere in the window joins the library
        for f in get_dropped_files() {
            if let Some(path) = f.path {
                if is_midi(&path) {
                    app.import_midi(&path);
                }
            }
        }

        // ---------------- header ----------------
        ui::text(ui, "Subarashi Piano", pad, pad + 22.0, 25, &ui.fonts.inter_medium.clone(), ink(0.92));
        let search_w = (sw * 0.20).clamp(200.0, 280.0);
        let search_rect = Rect::new(sw - pad - search_w, pad - 4.0, search_w, 38.0);
        ui::text_input(ui, ui::hash_id("search"), search_rect, &mut self.search, "Search your pieces", 14);

        // columns
        let content_top = pad + 54.0;
        let gutter = (sw * 0.024).clamp(20.0, 34.0);
        let right_w = (sw * 0.205).clamp(215.0, 265.0);
        let left_w = sw - pad * 2.0 - gutter - right_w;
        let lx = pad;
        let rx = pad + left_w + gutter;

        // ---------------- hero card ----------------
        let hero_h = (sh * 0.35).clamp(240.0, 360.0);
        let hero = Rect::new(lx, content_top, left_w, hero_h);
        let current = app.library.current_id.clone();
        let entry = app.library.piece(&current).cloned().unwrap_or_else(|| app.library.pieces[0].clone());
        self.draw_hero(app, ui, &entry, hero);

        // ---------------- pieces table ----------------
        let mut y = hero.y + hero.h + 30.0;
        ui::text(ui, "Your pieces", lx, y, 20, &ui.fonts.inter_medium.clone(), ink(0.9));
        y += 16.0;

        let q = self.search.trim().to_lowercase();
        let mut filtered: Vec<PieceEntry> = app
            .library
            .pieces
            .iter()
            .filter(|p| q.is_empty() || p.title.to_lowercase().contains(&q) || p.subtitle.to_lowercase().contains(&q))
            .cloned()
            .collect();
        // most recently played first; untouched pieces follow in the order they arrived
        filtered.sort_by(|a, b| match (a.last_played, b.last_played) {
            (Some(x), Some(y)) => y.partial_cmp(&x).unwrap_or(std::cmp::Ordering::Equal),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.added_at.partial_cmp(&b.added_at).unwrap_or(std::cmp::Ordering::Equal),
        });

        let heads_y = y + 4.0;
        let rows_top = heads_y + 22.0;
        let row_h = (sh * 0.066).clamp(46.0, 58.0);
        let table_bottom = sh - 42.0;

        if !filtered.is_empty() {
            for (h, frac) in [("Piece", 0.0f32), ("Length", 0.55), ("Reached", 0.70), ("Last played", 0.87)] {
                let hx = lx + left_w * frac + if frac == 0.0 { 74.0 } else { 0.0 };
                ui::text(ui, h, hx, heads_y, 11, &ui.fonts.inter_medium.clone(), ink(0.35));
            }
            draw_line(lx, heads_y + 10.0, lx + left_w, heads_y + 10.0, 1.0, Color::new(1.0, 1.0, 1.0, 0.07));
        }

        // the wheel scrolls the rows when they overflow
        let table_rect = Rect::new(lx, rows_top, left_w, table_bottom - rows_top);
        if ui.hovering(table_rect) {
            let (_, wy) = mouse_wheel();
            if wy.abs() > 0.01 {
                self.scroll = (self.scroll - wy * 44.0).max(0.0);
            }
        }
        let total_rows_h = filtered.len() as f32 * row_h;
        let visible_h = (table_bottom - rows_top).max(0.0);
        self.scroll = self.scroll.min((total_rows_h - visible_h).max(0.0));

        let mut ry = rows_top + 8.0 - self.scroll;
        for piece in &filtered {
            if ry + row_h > rows_top + 4.0 && ry < table_bottom - 2.0 {
                self.draw_piece_row(app, ui, piece, Rect::new(lx, ry, left_w, row_h), now);
            }
            ry += row_h;
        }
        if filtered.is_empty() && !q.is_empty() {
            ui::text(ui, "Nothing in your library matches that.", lx + 74.0, ry + 24.0, 14, &ui.fonts.inter_light.clone(), ink(0.4));
        }

        // ---------------- right column ----------------
        let mut cy = content_top + 4.0;
        cy = self.draw_week(app, ui, rx, cy, right_w, now);
        cy += 26.0;
        cy = self.draw_add_piece(app, ui, rx, cy, right_w);
        cy += 26.0;
        self.draw_wallpapers(app, ui, rx, cy, right_w);

        // ---------------- footer ----------------
        ui::text(ui, "Free and open source", pad, sh - 16.0, 11, &ui.fonts.inter_light.clone(), ink(0.30));
        let note = "Practice times grow as you play";
        let nw = ui::measure(ui, note, 11, &ui.fonts.inter_light);
        ui::text(ui, note, sw - pad - nw, sh - 16.0, 11, &ui.fonts.inter_light.clone(), ink(0.30));
    }

    /// the hero: a living window into the piece you last touched
    fn draw_hero(&mut self, app: &mut App, ui: &mut Ui, entry: &PieceEntry, rect: Rect) {
        draw_rounded_rect(rect.x, rect.y, rect.w, rect.h, 18.0, Color::new(0.055, 0.13, 0.095, 1.0));

        // the piece drifts onward silently inside the card
        let inner = Rect::new(rect.x + 3.0, rect.y + 3.0, rect.w - 6.0, rect.h - 6.0);
        if let Some(score) = self.score_of(entry) {
            let dur = score.duration.max(1.0);
            let base = if entry.finished() { 0.0 } else { entry.furthest_second.max(0.0) };
            let mut pos = base + (ui.time * 0.9) % 45.0;
            if pos > dur - 1.0 {
                pos = (ui.time * 0.9) % dur;
            }
            draw_mini_scene(score, pos, inner, 14.0);
        }

        // a gradient scrim from the left so the type reads effortlessly
        let scrim_w = rect.w * 0.52;
        let steps = 64;
        for i in 0..steps {
            let f = i as f32 / steps as f32;
            let a = (1.0 - f) * (1.0 - f) * 0.55;
            draw_rectangle(rect.x + scrim_w * f, rect.y + 2.0, scrim_w / steps as f32 + 1.0, rect.h - 4.0, Color::new(0.02, 0.05, 0.035, a));
        }

        // title + composer, upper left
        let tx = rect.x + 30.0;
        let ty = rect.y + 62.0;
        ui::text(ui, &entry.title, tx, ty, 38, &ui.fonts.inter_light.clone(), ink(0.96));
        ui::text(ui, &entry.subtitle, tx + 2.0, ty + 24.0, 14, &ui.fonts.inter_light.clone(), ink(0.55));

        // continue pill — the one bright invitation, white on green
        let pill_w = 142.0;
        let pill_h = 44.0;
        let pill = Rect::new(rect.x + rect.w - pill_w - 26.0, rect.y + 24.0, pill_w, pill_h);
        let hover = ui.hovering(pill);
        draw_rounded_rect(pill.x, pill.y, pill.w, pill.h, pill_h / 2.0, Color::new(0.93, 0.95, 0.90, if hover { 1.0 } else { 0.9 }));
        let label = if entry.started() && !entry.finished() { "Continue" } else { "Play" };
        let lw = ui::measure(ui, label, 15, &ui.fonts.inter_medium);
        let dark = Color::new(0.05, 0.11, 0.08, 1.0);
        let tri_x = pill.x + (pill.w - lw) / 2.0 - 14.0;
        let mid = pill.y + pill.h / 2.0;
        draw_triangle(vec2(tri_x, mid - 6.5), vec2(tri_x, mid + 6.5), vec2(tri_x + 9.5, mid), dark);
        ui::text(ui, label, pill.x + (pill.w - lw) / 2.0 + 7.0, mid + 5.5, 15, &ui.fonts.inter_medium.clone(), dark);

        // progress whispers to the pill's left
        let (line1, line2) = hero_progress(entry);
        let w1 = ui::measure(ui, &line1, 13, &ui.fonts.inter);
        ui::text(ui, &line1, pill.x - 24.0 - w1, rect.y + 38.0, 13, &ui.fonts.inter.clone(), ink(0.78));
        let w2 = ui::measure(ui, &line2, 12, &ui.fonts.inter_light);
        ui::text(ui, &line2, pill.x - 24.0 - w2, rect.y + 56.0, 12, &ui.fonts.inter_light.clone(), ink(0.5));

        if hover && ui.mouse_pressed {
            ui.consume();
            app.open_piece(&entry.id.clone());
        }
    }

    /// one row of the table: play button, thumbnail, names, numbers, progress
    fn draw_piece_row(&mut self, app: &mut App, ui: &mut Ui, piece: &PieceEntry, rect: Rect, now: f64) {
        let hover = ui.hovering(rect);
        if hover {
            draw_rounded_rect(rect.x - 8.0, rect.y + 2.0, rect.w + 16.0, rect.h - 4.0, 12.0, Color::new(1.0, 1.0, 1.0, 0.04));
        }
        let cy = rect.y + rect.h / 2.0;

        // play circle
        let pcx = rect.x + 20.0;
        let pr = 14.0;
        draw_circle_lines(pcx, cy, pr, 1.2, Color::new(1.0, 1.0, 1.0, if hover { 0.7 } else { 0.32 }));
        if hover {
            draw_circle(pcx, cy, pr, Color::new(1.0, 1.0, 1.0, 0.08));
        }
        draw_triangle(vec2(pcx - 2.5, cy - 5.0), vec2(pcx - 2.5, cy + 5.0), vec2(pcx + 5.0, cy), ink(if hover { 0.9 } else { 0.55 }));

        // thumbnail: a frozen miniature of the piece
        let th_w = rect.h * 1.7;
        let th_h = rect.h - 16.0;
        let th = Rect::new(rect.x + 46.0, cy - th_h / 2.0, th_w, th_h);
        self.draw_piece_thumb(piece, th);

        // title over composer
        let nx = rect.x + 46.0 + th_w + 14.0;
        ui::text(ui, &piece.title, nx, cy - 1.0, 15, &ui.fonts.inter.clone(), ink(0.88));
        ui::text(ui, &piece.subtitle, nx, cy + 16.0, 11, &ui.fonts.inter_light.clone(), ink(0.42));

        // length / reached / last played, aligned with the headings
        ui::text(ui, &fmt_duration(piece.duration), rect.x + rect.w * 0.55, cy + 4.0, 13, &ui.fonts.inter_light.clone(), ink(0.6));

        let reached_x = rect.x + rect.w * 0.70;
        let (words, frac) = reached_text(piece);
        ui::text(ui, &words, reached_x, cy - 3.0, 12, &ui.fonts.inter.clone(), ink(0.68));
        let track_w = rect.w * 0.14;
        draw_rounded_rect(reached_x, cy + 5.0, track_w, 3.0, 1.5, Color::new(1.0, 1.0, 1.0, 0.12));
        if frac > 0.0 {
            draw_rounded_rect(reached_x, cy + 5.0, track_w * frac, 3.0, 1.5, Color::new(0.93, 0.90, 0.82, 0.75));
        }

        ui::text(ui, &describe_last_played(piece.last_played, now), rect.x + rect.w * 0.87, cy + 4.0, 13, &ui.fonts.inter_light.clone(), ink(0.6));

        // the latest grade earned here, small and quiet beside the dates
        if let Some(attempt) = piece.attempts.last() {
            let gx = rect.x + rect.w * 0.855;
            let glow = match attempt.grade.as_str() {
                "S" | "A" => Color::new(0.90, 0.74, 0.33, 0.9),
                "B" | "C" => ink(0.7),
                _ => ink(0.45),
            };
            ui::text(ui, &attempt.grade, gx, cy + 5.0, 17, &ui.fonts.cormorant.clone(), glow);
        }

        // anywhere on the row opens the piece
        if hover && ui.mouse_pressed && !ui.click_used {
            ui.consume();
            app.open_piece(&piece.id.clone());
        }
    }

    /// a frozen strip of falling notes for one piece, taken where the music
    /// is busiest — the thumbnail should show the piece at its most itself
    fn draw_piece_thumb(&mut self, piece: &PieceEntry, rect: Rect) {
        draw_rounded_rect(rect.x, rect.y, rect.w, rect.h, 5.0, Color::new(0.03, 0.07, 0.05, 1.0));
        if let Some(score) = self.score_of(piece) {
            let pos = busiest_moment(score, 4.0);
            let airs = [
                (0.03f32, 0.07f32, 0.05f32), // moss
                (0.035, 0.055, 0.075),       // dusk blue
                (0.075, 0.055, 0.04),        // sepia
                (0.05, 0.045, 0.075),        // violet hour
                (0.03, 0.065, 0.07),         // deep water
            ];
            let h = piece.id.bytes().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
            draw_mini_scene_tinted(score, pos, rect, 4.0, airs[(h as usize) % airs.len()]);
        }
        draw_rounded_rect_line(rect.x, rect.y, rect.w, rect.h, 5.0, 1.0, Color::new(1.0, 1.0, 1.0, 0.10));
    }

    /// the week in practice: a headline number, then seven little columns
    fn draw_week(&mut self, app: &App, ui: &mut Ui, x: f32, y: f32, w: f32, now: f64) -> f32 {
        let mut cy = y;
        ui::text(ui, "This week", x, cy, 18, &ui.fonts.inter_medium.clone(), ink(0.85));
        cy += 40.0;

        let total = app.library.week_total_minutes(now);
        ui::text(ui, &fmt_hours_minutes(total), x, cy, 33, &ui.fonts.inter_light.clone(), ink(0.94));
        cy += 20.0;

        let last = app.library.last_week_total_minutes(now);
        let sub = if total <= 0.0 && last <= 0.0 {
            "The quiet before the first note".to_string()
        } else {
            let diff = total - last;
            if diff.abs() < 1.0 {
                "Even with last week".to_string()
            } else if diff > 0.0 {
                format!("{} minutes more than last week", diff.round() as i32)
            } else {
                format!("{} minutes less than last week", (-diff).round() as i32)
            }
        };
        ui::text(ui, &sub, x, cy, 12, &ui.fonts.inter_light.clone(), ink(0.42));
        cy += 20.0;

        // bars monday..sunday; today wears gold
        let minutes = app.library.week_minutes(now);
        let max = minutes.iter().cloned().fold(20.0f32, f32::max);
        let bw = (w - 6.0 * 8.0) / 7.0;
        let chart_h = 64.0;
        let today_dow = crate::library::weekday(crate::library::days_since_epoch(now)) as usize;
        for (i, m) in minutes.iter().enumerate() {
            let bx = x + i as f32 * (bw + 8.0);
            let frac = *m / max;
            let bh = (chart_h * frac).max(2.0);
            let is_today = i == today_dow;
            let col = if is_today { gold() } else { Color::new(0.45, 0.52, 0.46, 0.55) };
            let v = format!("{}", m.round() as i32);
            let vw = ui::measure(ui, &v, 10, &ui.fonts.inter_light);
            ui::text(ui, &v, bx + (bw - vw) / 2.0, cy - 4.0, 10, &ui.fonts.inter_light.clone(), ink(if *m >= 1.0 { 0.5 } else { 0.22 }));
            draw_rounded_rect(bx, cy + (chart_h - bh), bw, bh, 3.0, col);
            let day = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][i];
            let dw = ui::measure(ui, day, 10, &ui.fonts.inter_light);
            ui::text(ui, day, bx + (bw - dw) / 2.0, cy + chart_h + 15.0, 10, &ui.fonts.inter_light.clone(), ink(if is_today { 0.8 } else { 0.45 }));
        }
        cy + chart_h + 22.0
    }

    /// the dashed invitation to add music
    fn draw_add_piece(&mut self, app: &mut App, ui: &mut Ui, x: f32, y: f32, w: f32) -> f32 {
        ui::text(ui, "Add a piece", x, y, 18, &ui.fonts.inter_medium.clone(), ink(0.85));
        let zone = Rect::new(x, y + 12.0, w, 100.0);
        let hover = ui.hovering(zone);

        draw_rounded_rect(zone.x, zone.y, zone.w, zone.h, 14.0, Color::new(1.0, 1.0, 1.0, if hover { 0.05 } else { 0.025 }));
        dashed_rounded_rect(zone.x, zone.y, zone.w, zone.h, 14.0, Color::new(1.0, 1.0, 1.0, if hover { 0.42 } else { 0.20 }));

        // upload arrow
        let cx = zone.x + zone.w / 2.0;
        let ay = zone.y + 28.0;
        let ac = ink(if hover { 0.8 } else { 0.5 });
        draw_line(cx, ay + 9.0, cx, ay - 7.0, 2.0, ac);
        draw_line(cx, ay - 7.0, cx - 5.5, ay - 0.5, 2.0, ac);
        draw_line(cx, ay - 7.0, cx + 5.5, ay - 0.5, 2.0, ac);
        draw_line(cx - 8.5, ay + 11.0, cx + 8.5, ay + 11.0, 2.0, ac);

        let l1 = "Drop a MIDI file here";
        let w1 = ui::measure(ui, l1, 13, &ui.fonts.inter);
        ui::text(ui, l1, cx - w1 / 2.0, zone.y + 62.0, 13, &ui.fonts.inter.clone(), ink(0.75));
        let l2 = "or choose one from this computer";
        let w2 = ui::measure(ui, l2, 11, &ui.fonts.inter_light);
        ui::text(ui, l2, cx - w2 / 2.0, zone.y + 81.0, 11, &ui.fonts.inter_light.clone(), ink(0.42));

        if hover && ui.mouse_pressed {
            ui.consume();
            if let Some(path) = rfd::FileDialog::new().add_filter("midi music", &["mid", "midi"]).pick_file() {
                app.import_midi(&path);
            }
        }
        zone.y + zone.h
    }

    /// the wallpaper wall: eight small worlds to play inside
    fn draw_wallpapers(&mut self, app: &mut App, ui: &mut Ui, x: f32, y: f32, w: f32) {
        ui::text(ui, "Wallpaper", x, y, 18, &ui.fonts.inter_medium.clone(), ink(0.85));
        let gap = 10.0;
        let cell_w = (w - gap) / 2.0;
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
        for (i, (id, name, kind)) in builtins.iter().enumerate() {
            let col = i % 2;
            let row = i / 2;
            let cx = x + col as f32 * (cell_w + gap);
            let cy = y + 12.0 + row as f32 * (cell_h + 16.0 + gap);
            if cy > screen_height() - 30.0 {
                continue;
            }
            let tex = self.wp_thumb(id, *kind).clone();
            let rect = Rect::new(cx, cy, cell_w, cell_h);
            let hover = ui.hovering(rect);
            let selected = app.settings.wallpaper_id == *id;
            draw_texture_ex(&tex, cx, cy, WHITE, DrawTextureParams { dest_size: Some(vec2(cell_w, cell_h)), ..Default::default() });
            if selected {
                draw_rounded_rect_line(cx - 1.5, cy - 1.5, cell_w + 3.0, cell_h + 3.0, 8.0, 2.0, Color::new(0.93, 0.95, 0.90, 0.95));
            } else if hover {
                draw_rounded_rect_line(cx, cy, cell_w, cell_h, 7.0, 1.0, Color::new(1.0, 1.0, 1.0, 0.4));
            }
            ui::text(ui, name, cx + 2.0, cy + cell_h + 11.0, 10, &ui.fonts.inter_light.clone(), ink(if selected { 0.85 } else { 0.45 }));
            if hover && ui.mouse_pressed {
                ui.consume();
                app.settings.wallpaper_id = id.clone();
                app.invalidate_wallpaper();
                app.settings.save();
            }
        }
    }

    fn wp_thumb(&mut self, id: &str, kind: ProcKind) -> &Texture2D {
        if !self.wp_thumbs.contains_key(id) {
            let img = crate::render::wallpaper::generate_sized(kind, 0.0, 132, 88);
            let tex = Texture2D::from_image(&img);
            tex.set_filter(FilterMode::Linear);
            self.wp_thumbs.insert(id.to_string(), tex);
        }
        self.wp_thumbs.get(id).unwrap()
    }
}

fn is_midi(path: &std::path::Path) -> bool {
    path.extension()
        .map(|e| {
            let e = e.to_string_lossy().to_lowercase();
            e == "mid" || e == "midi"
        })
        .unwrap_or(false)
}

/// the two quiet lines of progress at the hero's shoulder
fn hero_progress(entry: &PieceEntry) -> (String, String) {
    if !entry.started() {
        return (format!("{} long", fmt_duration(entry.duration)), "Not started yet".into());
    }
    if entry.finished() {
        return ("Whole piece".into(), "Play it again?".into());
    }
    let bar = entry.furthest_bar.max(1);
    let total = entry.total_bars.max(bar);
    (format!("Bar {} of {}", bar, total), format!("{} left", fmt_duration(entry.seconds_left())))
}

fn reached_text(piece: &PieceEntry) -> (String, f32) {
    if piece.finished() {
        return ("Whole piece".into(), 1.0);
    }
    if !piece.started() {
        return ("Not started".into(), 0.0);
    }
    let bar = piece.furthest_bar.max(1);
    let total = piece.total_bars.max(bar).max(1);
    (format!("Bar {} of {}", bar, total), bar as f32 / total as f32)
}

/// a miniature of the player scene: notes falling toward a sliver of keyboard.
/// drawn with plain shapes, so it costs nothing and animates for free
pub fn draw_mini_scene(score: &Score, pos: f32, rect: Rect, keybed_h: f32) {
    draw_mini_scene_tinted(score, pos, rect, keybed_h, (0.03, 0.07, 0.05));
}

/// each piece's thumbnail wears its own weather — a whisper of blue for one,
/// sepia for another — so the shelf reads as a row of different rooms
pub fn draw_mini_scene_tinted(score: &Score, pos: f32, rect: Rect, keybed_h: f32, air: (f32, f32, f32)) {
    let horizon = rect.y + rect.h - keybed_h;
    let span = 4.5f32;
    let coral = Color::new(0.94, 0.48, 0.39, 0.95);
    let goldc = Color::new(0.90, 0.74, 0.33, 0.95);

    // the air inside darkens gently toward the top, in fine seamless steps
    let steps = 48;
    for i in 0..steps {
        let f = i as f32 / steps as f32;
        let light = (1.0 - f) * 0.05;
        draw_rectangle(
            rect.x,
            rect.y + rect.h * f,
            rect.w,
            rect.h / steps as f32 + 1.0,
            Color::new(air.0 + light * 0.4, air.1 + light, air.2 + light * 0.6, 0.55),
        );
    }

    let mut lo = 21i32;
    let mut hi = 108i32;
    for n in &score.notes {
        lo = lo.min(n.p as i32);
        hi = hi.max(n.p as i32);
    }
    let range = (hi - lo).max(24) as f32;
    let speed = (horizon - rect.y) / span;

    for n in &score.notes {
        let until = n.t - pos;
        if until > span || n.t + n.d < pos - 0.3 {
            continue;
        }
        let x = rect.x + 5.0 + (n.p as i32 - lo) as f32 / range * (rect.w - 10.0);
        let w = ((rect.w - 10.0) / range * 0.6).max(1.5);
        let y_bot = horizon - (until * speed).max(0.0);
        let h = (n.d * speed).max(2.0);
        let mut y_top = y_bot - h;
        if y_bot < rect.y || y_top > horizon {
            continue;
        }
        let mut draw_bot = y_bot.min(horizon);
        y_top = y_top.max(rect.y);
        draw_bot = draw_bot.max(y_top);
        if draw_bot - y_top < 0.5 {
            continue;
        }
        let col = if n.hand == Hand::R { goldc } else { coral };
        let a = if until < 0.0 { 0.5 } else { 1.0 };
        draw_rounded_rect(x - w / 2.0, y_top, w, draw_bot - y_top, w * 0.35, Color::new(col.r, col.g, col.b, col.a * a));
    }

    // the keybed: ivory strip with black ticks in the piano pattern
    draw_rectangle(rect.x, horizon, rect.w, keybed_h, Color::new(0.90, 0.89, 0.84, 1.0));
    let keys = 28;
    for k in 0..keys {
        if matches!(k % 12, 1 | 3 | 6 | 8 | 10) {
            let kx = rect.x + k as f32 / keys as f32 * rect.w;
            draw_rectangle(kx, horizon, rect.w / keys as f32 * 0.6, keybed_h * 0.62, Color::new(0.08, 0.09, 0.09, 1.0));
        }
    }
    draw_rectangle(rect.x, horizon, rect.w, 1.0, Color::new(0.0, 0.0, 0.0, 0.4));
}

/// dashes along a rounded rect — the drop zone's stitching.
/// the path is sampled densely, then walked dash on, gap off
fn dashed_rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    let n = 240usize;
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        pts.push(rr_point(x, y, w, h, r, i as f32 / n as f32));
    }
    let dash = 6.0f32;
    let gap = 4.5f32;
    let mut on = true;
    let mut remain = dash;
    for i in 0..n {
        let a = pts[i];
        let b = pts[i + 1];
        let seg = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt().max(0.001);
        let mut consumed = 0.0f32;
        while consumed < seg {
            let step = remain.min(seg - consumed);
            if on {
                let f0 = consumed / seg;
                let f1 = (consumed + step) / seg;
                draw_line(
                    a.0 + (b.0 - a.0) * f0,
                    a.1 + (b.1 - a.1) * f0,
                    a.0 + (b.0 - a.0) * f1,
                    a.1 + (b.1 - a.1) * f1,
                    1.3,
                    color,
                );
            }
            consumed += step;
            remain -= step;
            if remain <= 0.001 {
                on = !on;
                remain = if on { dash } else { gap };
            }
        }
    }
}

/// a point on the rounded rectangle's perimeter, t in 0..1 clockwise from
/// the top edge, straight runs alternating with quarter-arc corners
fn rr_point(x: f32, y: f32, w: f32, h: f32, r: f32, t: f32) -> (f32, f32) {
    let sw = (w - 2.0 * r).max(0.0);
    let sh = (h - 2.0 * r).max(0.0);
    let arc = std::f32::consts::FRAC_PI_2 * r;
    let total = 2.0 * sw + 2.0 * sh + 4.0 * arc;
    let mut d = (t.fract() + 1.0).fract() * total;

    // top edge, left to right
    if d < sw {
        return (x + r + d, y);
    }
    d -= sw;
    // top-right corner
    if d < arc {
        let a = -std::f32::consts::FRAC_PI_2 + d / r;
        return (x + w - r + a.cos() * r, y + r + a.sin() * r);
    }
    d -= arc;
    // right edge, top to bottom
    if d < sh {
        return (x + w, y + r + d);
    }
    d -= sh;
    // bottom-right corner
    if d < arc {
        let a = d / r;
        return (x + w - r + a.cos() * r, y + h - r + a.sin() * r);
    }
    d -= arc;
    // bottom edge, right to left
    if d < sw {
        return (x + w - r - d, y + h);
    }
    d -= sw;
    // bottom-left corner
    if d < arc {
        let a = std::f32::consts::FRAC_PI_2 + d / r;
        return (x + r + a.cos() * r, y + h - r + a.sin() * r);
    }
    d -= arc;
    // left edge, bottom to top
    if d < sh {
        return (x, y + h - r - d);
    }
    d -= sh;
    // top-left corner
    let a = std::f32::consts::PI + d / r;
    (x + r + a.cos() * r, y + r + a.sin() * r)
}

/// the second where a window of `width` seconds holds the most note-ons —
/// where the piece is most itself
pub fn busiest_moment(score: &Score, width: f32) -> f32 {
    if score.notes.is_empty() {
        return 0.0;
    }
    let mut ons: Vec<f32> = score.notes.iter().map(|n| n.t).collect();
    ons.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut best_t = ons[0];
    let mut best_count = 0usize;
    let mut j = 0usize;
    for i in 0..ons.len() {
        while j < ons.len() && ons[j] < ons[i] + width {
            j += 1;
        }
        if j - i > best_count {
            best_count = j - i;
            best_t = ons[i];
        }
    }
    (best_t - 0.5).max(0.0)
}
