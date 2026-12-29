//! A small immediate-mode UI toolkit for the player's chrome.
//!
//! Calm and uncluttered is the whole point: thin lines, quiet fills, generous
//! spacing, and type set in Inter with titles in Cormorant Garamond. Every
//! control honours the chrome fade — when the music plays and the mouse rests,
//! everything dissolves.

use macroquad::prelude::*;

pub struct UiFonts {
    pub inter: Font,
    pub inter_light: Font,
    pub inter_medium: Font,
    pub cormorant: Font,
}

pub struct Ui {
    pub fonts: UiFonts,
    pub mouse: Vec2,
    pub mouse_down: bool,
    pub mouse_pressed: bool,
    pub mouse_released: bool,
    /// widget id currently being dragged
    pub active: Option<u64>,
    /// accumulated seconds — drives fades and pulses
    pub time: f32,
    /// opacity of the chrome as a whole
    pub alpha: f32,
    /// true when the click this frame was consumed by a widget
    pub click_used: bool,
}

impl Ui {
    pub fn new(fonts: UiFonts) -> Self {
        Ui {
            fonts,
            mouse: vec2(0.0, 0.0),
            mouse_down: false,
            mouse_pressed: false,
            mouse_released: false,
            active: None,
            time: 0.0,
            alpha: 1.0,
            click_used: false,
        }
    }

    /// call once per frame before laying out widgets
    pub fn begin(&mut self, dt: f32) {
        let (mx, my) = mouse_position();
        let new_mouse = vec2(mx, my);
        self.time += dt;
        self.mouse = new_mouse;
        self.mouse_down = is_mouse_button_down(MouseButton::Left);
        self.mouse_pressed = is_mouse_button_pressed(MouseButton::Left);
        self.mouse_released = is_mouse_button_released(MouseButton::Left);
        self.click_used = false;
        if self.mouse_released {
            self.active = None;
        }
    }

    pub fn ink(&self, a: f32) -> Color {
        Color::new(0.93, 0.90, 0.82, a * self.alpha)
    }

    pub fn hovering(&self, rect: Rect) -> bool {
        rect.contains(self.mouse)
    }

    /// absorb the click so nothing underneath reacts to it
    pub fn consume(&mut self) {
        self.click_used = true;
    }
}

pub fn hash_id(s: &str) -> u64 {
    let mut h = 1469598103934665603u64;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

pub fn text(_ui: &Ui, s: &str, x: f32, y: f32, size: u16, font: &Font, color: Color) -> Vec2 {
    let dims = draw_text_ex(
        s,
        x,
        y,
        TextParams { font: Some(font), font_size: size, color, ..Default::default() },
    );
    vec2(dims.width, dims.height)
}

pub fn measure(_ui: &Ui, s: &str, size: u16, font: &Font) -> f32 {
    measure_text(s, Some(font), size, 1.0).width.max(0.0) + size as f32 * 0.02
}

fn rr(x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    crate::render::shapes::draw_rounded_rect(x, y, w, h, r, color);
}

fn rr_line(x: f32, y: f32, w: f32, h: f32, r: f32, thick: f32, color: Color) {
    crate::render::shapes::draw_rounded_rect_line(x, y, w, h, r, thick, color);
}

/// a quiet pill button; returns true when clicked
pub fn button(ui: &mut Ui, rect: Rect, label: &str, size: u16) -> bool {
    let hover = ui.hovering(rect) && ui.alpha > 0.6;
    rr(rect.x, rect.y, rect.w, rect.h, rect.h * 0.5, Color::new(1.0, 1.0, 1.0, (if hover { 0.09 } else { 0.04 }) * ui.alpha));
    rr_line(rect.x, rect.y, rect.w, rect.h, rect.h * 0.5, 1.0, Color::new(1.0, 1.0, 1.0, (if hover { 0.30 } else { 0.14 }) * ui.alpha));
    let color = ui.ink(if hover { 0.95 } else { 0.62 });
    let w = measure(ui, label, size, &ui.fonts.inter);
    text(
        ui,
        label,
        rect.x + (rect.w - w) / 2.0,
        rect.y + rect.h / 2.0 + size as f32 * 0.36,
        size,
        &ui.fonts.inter.clone(),
        color,
    );
    if hover && ui.mouse_pressed {
        ui.consume();
        return true;
    }
    false
}

/// an icon button: a soft circle with a glyph drawn by the caller
pub fn icon_button(ui: &mut Ui, cx: f32, cy: f32, r: f32, draw_icon: impl FnOnce(&Ui, f32, f32, f32, Color)) -> bool {
    let rect = Rect::new(cx - r, cy - r, r * 2.0, r * 2.0);
    let hover = ui.hovering(rect) && ui.alpha > 0.6;
    let fill = if hover { 0.13 } else { 0.07 };
    draw_circle(cx, cy, r, Color::new(0.02, 0.03, 0.03, 0.55 * ui.alpha));
    draw_circle(cx, cy, r, Color::new(1.0, 1.0, 1.0, fill * ui.alpha));
    draw_circle_lines(cx, cy, r, 1.0, Color::new(1.0, 1.0, 1.0, (if hover { 0.30 } else { 0.16 }) * ui.alpha));
    let color = ui.ink(if hover { 0.95 } else { 0.7 });
    draw_icon(ui, cx, cy, r, color);
    if hover && ui.mouse_pressed {
        ui.consume();
        return true;
    }
    false
}

pub fn icon_play(ui: &Ui, cx: f32, cy: f32, r: f32, color: Color) {
    #![allow(unused_variables)]
    let s = r * 0.62;
    draw_triangle(
        vec2(cx - s * 0.45, cy - s * 0.75),
        vec2(cx - s * 0.45, cy + s * 0.75),
        vec2(cx + s * 0.85, cy),
        color,
    );
    let _ = ui;
}

pub fn icon_pause(ui: &Ui, cx: f32, cy: f32, r: f32, color: Color) {
    let s = r * 0.5;
    let w = r * 0.22;
    rr(cx - s - w * 0.4, cy - s, w, s * 2.0, w * 0.4, color);
    rr(cx + s - w * 0.6, cy - s, w, s * 2.0, w * 0.4, color);
    let _ = ui;
}

pub fn icon_gear(ui: &Ui, cx: f32, cy: f32, r: f32, color: Color) {
    let _ = ui;
    let inner = r * 0.32;
    draw_circle_lines(cx, cy, inner, r * 0.13, color);
    for i in 0..8 {
        let a = i as f32 / 8.0 * std::f32::consts::TAU;
        let x0 = cx + a.cos() * r * 0.48;
        let y0 = cy + a.sin() * r * 0.48;
        let x1 = cx + a.cos() * r * 0.72;
        let y1 = cy + a.sin() * r * 0.72;
        draw_line(x0, y0, x1, y1, r * 0.13, color);
    }
}

pub fn icon_folder(ui: &Ui, cx: f32, cy: f32, r: f32, color: Color) {
    let _ = ui;
    let s = r * 0.72;
    // a simple folder outline: tabbed top, open body
    let x0 = cx - s;
    let x1 = cx + s;
    let y0 = cy - s * 0.62;
    let y1 = cy + s * 0.62;
    let lw = r * 0.12;
    draw_line(x0, y0, x0, y1, lw, color);
    draw_line(x0, y1, x1, y1, lw, color);
    draw_line(x1, y1, x1, y0 + s * 0.28, lw, color);
    draw_line(x1, y0 + s * 0.28, x0 + s * 0.72, y0 + s * 0.28, lw, color);
    draw_line(x0 + s * 0.72, y0 + s * 0.28, x0 + s * 0.52, y0, lw, color);
    draw_line(x0 + s * 0.52, y0, x0, y0, lw, color);
}

pub fn icon_notes(ui: &Ui, cx: f32, cy: f32, r: f32, color: Color) {
    let _ = ui;
    // a tiny pair of beamed quavers
    let s = r * 0.85;
    draw_line(cx - s * 0.5, cy - s * 0.55, cx + s * 0.5, cy - s * 0.75, r * 0.16, color);
    draw_line(cx - s * 0.5, cy - s * 0.55, cx - s * 0.5, cy + s * 0.35, r * 0.12, color);
    draw_line(cx + s * 0.5, cy - s * 0.75, cx + s * 0.5, cy + s * 0.15, r * 0.12, color);
    draw_ellipse(cx - s * 0.58, cy + s * 0.32, s * 0.28, s * 0.2, 0.0, color);
    draw_ellipse(cx + s * 0.42, cy + s * 0.12, s * 0.28, s * 0.2, 0.0, color);
}

/// a horizontal slider; returns the value while it changes
pub fn slider(ui: &mut Ui, id: u64, rect: Rect, value: f32) -> Option<f32> {
    let value = value.clamp(0.0, 1.0);
    let cy = rect.y + rect.h / 2.0;
    let knob_x = rect.x + rect.w * value;

    let hover = ui.hovering(Rect::new(rect.x - 6.0, rect.y - 6.0, rect.w + 12.0, rect.h + 12.0)) && ui.alpha > 0.6;
    let active = ui.active == Some(id);

    if hover && ui.mouse_pressed && ui.active.is_none() {
        ui.active = Some(id);
        ui.consume();
    }

    // track
    rr(rect.x, cy - 1.0, rect.w, 2.0, 1.0, Color::new(1.0, 1.0, 1.0, (if active || hover { 0.30 } else { 0.20 }) * ui.alpha));
    rr(rect.x, cy - 1.0, rect.w * value, 2.0, 1.0, ui.ink(if active || hover { 0.85 } else { 0.55 }));
    // knob
    let kr = if active || hover { 5.5 } else { 4.0 };
    draw_circle(knob_x, cy, kr + 2.5, Color::new(0.02, 0.03, 0.03, 0.45 * ui.alpha));
    draw_circle(knob_x, cy, kr, ui.ink(0.92));

    if active {
        if ui.mouse_down {
            let v = ((ui.mouse.x - rect.x) / rect.w).clamp(0.0, 1.0);
            return Some(v);
        } else {
            ui.active = None;
        }
    }
    None
}

/// a slim toggle switch
pub fn toggle(ui: &mut Ui, rect: Rect, on: bool) -> bool {
    let hover = ui.hovering(rect) && ui.alpha > 0.6;
    let r = rect.h / 2.0;
    rr(rect.x, rect.y, rect.w, rect.h, r, Color::new(1.0, 1.0, 1.0, (if on { 0.22 } else { 0.08 }) * ui.alpha));
    rr_line(rect.x, rect.y, rect.w, rect.h, r, 1.0, Color::new(1.0, 1.0, 1.0, (if hover { 0.35 } else { 0.18 }) * ui.alpha));
    let knob_r = r - 2.5;
    let kx = if on { rect.x + rect.w - r } else { rect.x + r };
    draw_circle(kx, rect.y + r, knob_r, ui.ink(if on { 0.95 } else { 0.5 }));
    if hover && ui.mouse_pressed {
        ui.consume();
        return true;
    }
    false
}

/// a row of mutually exclusive options — returns the index clicked
pub fn segmented(ui: &mut Ui, rect: Rect, options: &[&str], current: usize) -> Option<usize> {
    let n = options.len();
    let gap = 4.0;
    let w = (rect.w - gap * (n - 1) as f32) / n as f32;
    let mut picked = None;
    for (i, opt) in options.iter().enumerate() {
        let x = rect.x + i as f32 * (w + gap);
        let r = Rect::new(x, rect.y, w, rect.h);
        let hover = ui.hovering(r) && ui.alpha > 0.6;
        let selected = i == current;
        if selected {
            rr(r.x, r.y, r.w, r.h, 6.0, Color::new(1.0, 1.0, 1.0, 0.14 * ui.alpha));
        } else if hover {
            rr(r.x, r.y, r.w, r.h, 6.0, Color::new(1.0, 1.0, 1.0, 0.06 * ui.alpha));
        }
        let color = ui.ink(if selected { 0.95 } else if hover { 0.75 } else { 0.5 });
        let size = 13u16;
        let tw = measure(ui, opt, size, &ui.fonts.inter);
        text(ui, opt, r.x + (r.w - tw) / 2.0, r.y + r.h / 2.0 + size as f32 * 0.36, size, &ui.fonts.inter.clone(), color);
        if hover && ui.mouse_pressed {
            ui.consume();
            picked = Some(i);
        }
    }
    picked
}

/// a one-line text field with a pill outline. returns true when the text changed
pub fn text_input(ui: &mut Ui, id: u64, rect: Rect, value: &mut String, placeholder: &str, size: u16) -> bool {
    let hover = ui.hovering(rect);
    let focused = ui.active == Some(id);

    if ui.mouse_pressed {
        if hover {
            ui.active = Some(id);
            ui.consume();
        } else if focused {
            ui.active = None;
        }
    }

    let focused = ui.active == Some(id);
    let mut changed = false;
    if focused {
        while let Some(c) = get_char_pressed() {
            if c == '\x1b' {
                ui.active = None;
                continue;
            }
            if c >= ' ' && c != '\x7f' {
                value.push(c);
                changed = true;
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            value.pop();
            changed = true;
        }
        if is_key_pressed(KeyCode::Escape) {
            ui.active = None;
        }
    }

    // pill
    let edge = if focused { 0.45 } else if hover { 0.28 } else { 0.16 };
    rr(rect.x, rect.y, rect.w, rect.h, rect.h * 0.5, Color::new(1.0, 1.0, 1.0, 0.05 * ui.alpha));
    rr_line(rect.x, rect.y, rect.w, rect.h, rect.h * 0.5, 1.0, Color::new(1.0, 1.0, 1.0, edge * ui.alpha));

    let font = ui.fonts.inter_light.clone();
    let ty = rect.y + rect.h / 2.0 + size as f32 * 0.36;
    if value.is_empty() && !focused {
        text(ui, placeholder, rect.x + rect.h * 0.55, ty, size, &font, ui.ink(0.38));
    } else {
        text(ui, value, rect.x + rect.h * 0.55, ty, size, &font, ui.ink(0.85));
        // caret, breathing with the ui clock
        if focused && (ui.time * 1.6) % 2.0 < 1.1 {
            let tw = measure(ui, value, size, &font);
            let cx = rect.x + rect.h * 0.55 + tw + 2.0;
            draw_line(cx, rect.y + rect.h * 0.28, cx, rect.y + rect.h * 0.72, 1.5, ui.ink(0.7));
        }
    }
    changed
}

/// a small hand-drawn magnifier, for the search pill
pub fn icon_search(ui: &Ui, cx: f32, cy: f32, r: f32, color: Color) {
    let _ = ui;
    let ring = r * 0.52;
    draw_circle_lines(cx - r * 0.16, cy - r * 0.16, ring, r * 0.14, color);
    let a = std::f32::consts::FRAC_PI_4;
    let x0 = cx - r * 0.16 + a.cos() * ring;
    let y0 = cy - r * 0.16 + a.sin() * ring;
    draw_line(x0, y0, x0 + r * 0.42, y0 + r * 0.42, r * 0.14, color);
}

/// a house: the way back to the library
/// a metronome: the practice drawer's mark
pub fn icon_practice(ui: &Ui, cx: f32, cy: f32, r: f32, color: Color) {
    let _ = ui;
    let w = r * 0.72;
    let top = cy - r * 0.85;
    let bot = cy + r * 0.85;
    // the pyramid body
    draw_triangle(
        vec2(cx, top),
        vec2(cx - w, bot),
        vec2(cx + w, bot),
        color,
    );
    // the pendulum, slightly swung
    let pivot = vec2(cx, bot - r * 0.18);
    let tip = vec2(cx + r * 0.30, top + r * 0.34);
    draw_line(pivot.x, pivot.y, tip.x, tip.y, 2.0, Color::new(0.016, 0.028, 0.024, color.a));
    draw_circle(tip.x, tip.y, 2.2, Color::new(0.016, 0.028, 0.024, color.a));
}

pub fn icon_home(ui: &Ui, cx: f32, cy: f32, r: f32, color: Color) {
    let _ = ui;
    let s = r * 0.62;
    let lw = r * 0.13;
    // roof
    draw_line(cx - s, cy - s * 0.1, cx, cy - s, lw, color);
    draw_line(cx, cy - s, cx + s, cy - s * 0.1, lw, color);
    // walls
    draw_line(cx - s * 0.72, cy - s * 0.1, cx - s * 0.72, cy + s * 0.8, lw, color);
    draw_line(cx + s * 0.72, cy - s * 0.1, cx + s * 0.72, cy + s * 0.8, lw, color);
    draw_line(cx - s * 0.72, cy + s * 0.8, cx + s * 0.72, cy + s * 0.8, lw, color);
}
