//! Rounded rectangles and rings drawn as vertex-coloured meshes.
//! Vertex colours give us vertical gradients without any shaders.

use macroquad::prelude::*;

fn v(x: f32, y: f32, color: Color) -> Vertex {
    Vertex::new(x, y, 0.0, 0.0, 0.0, color)
}

/// Perimeter points of a rounded rectangle, counter-clockwise starting at the
/// top-left corner arc. Corners get `seg` points each.
fn perimeter(x: f32, y: f32, w: f32, h: f32, r: f32, seg: usize) -> Vec<(f32, f32)> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    if r < 0.5 {
        return vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    }
    let centers = [
        (x + w - r, y + r),         // top right
        (x + w - r, y + h - r),     // bottom right
        (x + r, y + h - r),         // bottom left
        (x + r, y + r),             // top left
    ];
    let mut pts = Vec::with_capacity(seg * 4 + 4);
    // start at the middle of the top edge for even spacing
    pts.push((x + w / 2.0, y));
    pts.push((x + w - r, y));
    for (i, &(cx, cy)) in centers.iter().enumerate() {
        let start = [-90.0f32, 0.0, 90.0, 180.0][i];
        for s in 0..=seg {
            let a = (start + 90.0 * s as f32 / seg as f32).to_radians();
            pts.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    // the top-left arc ends on the top edge at x+r; the loop closes along
    // the rest of the top edge back to the start — no corner point in between,
    // or the fan doubles back on itself and translucent fills show the seam
    pts.push((x + w / 2.0, y));
    pts
}

/// A rounded rectangle filled with a vertical gradient, as a triangle fan.
/// Because colour is a pure function of y, the fan interpolates correctly.
pub fn rounded_rect_gradient(x: f32, y: f32, w: f32, h: f32, r: f32, top: Color, bottom: Color) -> Mesh {
    let per = perimeter(x, y, w, h, r, 3);
    let mid_y = (y + y + h) / 2.0;
    let mid = Color::new(
        (top.r + bottom.r) / 2.0,
        (top.g + bottom.g) / 2.0,
        (top.b + bottom.b) / 2.0,
        (top.a + bottom.a) / 2.0,
    );
    let mut vertices = Vec::with_capacity(per.len() + 1);
    vertices.push(v(x + w / 2.0, mid_y, mid));
    for &(px, py) in &per {
        let t = if h > 0.0 { ((py - y) / h).clamp(0.0, 1.0) } else { 0.0 };
        let c = Color::new(
            top.r + (bottom.r - top.r) * t,
            top.g + (bottom.g - top.g) * t,
            top.b + (bottom.b - top.b) * t,
            top.a + (bottom.a - top.a) * t,
        );
        vertices.push(v(px, py, c));
    }
    let mut indices = Vec::with_capacity((per.len() + 2) * 3);
    for i in 1..vertices.len() {
        indices.push(0u16);
        indices.push(i as u16);
        indices.push((i % (vertices.len() - 1)) as u16 + 1);
    }
    Mesh { vertices, indices: indices.iter().map(|&i| i as u16).collect(), texture: None }
}

/// A rounded-rectangle outline (a ring) of a given thickness, single colour.
pub fn rounded_rect_ring(x: f32, y: f32, w: f32, h: f32, r: f32, thickness: f32, color: Color) -> Mesh {
    let outer = perimeter(x, y, w, h, r, 3);
    let xi = x + thickness;
    let yi = y + thickness;
    let wi = (w - thickness * 2.0).max(0.1);
    let hi = (h - thickness * 2.0).max(0.1);
    let inner = perimeter(xi, yi, wi, hi, (r - thickness).max(0.0), 3);

    let n = outer.len().min(inner.len());
    let mut vertices = Vec::with_capacity(n * 2);
    let mut indices = Vec::new();
    for i in 0..n {
        vertices.push(v(outer[i].0, outer[i].1, color));
        vertices.push(v(inner[i].0, inner[i].1, color));
    }
    for i in 0..n {
        let a = (i * 2) as u16;
        let b = ((i + 1) % n * 2) as u16;
        indices.extend([a, a + 1, b]);
        indices.extend([b, a + 1, b + 1]);
    }
    Mesh { vertices, indices, texture: None }
}

/// Simple solid rounded rectangle.
pub fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) -> Mesh {
    rounded_rect_gradient(x, y, w, h, r, color, color)
}

pub fn draw(mesh: &Mesh) {
    draw_mesh(mesh);
}

/// Convenience: draw a solid rounded rectangle immediately.
pub fn draw_rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    draw_mesh(&rounded_rect(x, y, w, h, r, color));
}

/// Convenience: draw a rounded rectangle outline immediately.
pub fn draw_rounded_rect_line(x: f32, y: f32, w: f32, h: f32, r: f32, thickness: f32, color: Color) {
    draw_mesh(&rounded_rect_ring(x, y, w, h, r, thickness, color));
}
