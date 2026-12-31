//! The one way shapes get drawn: as meshes whose colour changes smoothly from
//! corner to corner. No stacks of thin strips, so no bands and no seams.

use macroquad::prelude::*;

/// 0xRRGGBB to a colour
pub const fn rgb(v: u32) -> Color {
    Color::new(
        ((v >> 16) & 0xFF) as f32 / 255.0,
        ((v >> 8) & 0xFF) as f32 / 255.0,
        (v & 0xFF) as f32 / 255.0,
        1.0,
    )
}

pub fn alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

/// `a` with `t` of `b` stirred in, alpha included
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let m = |a: f32, b: f32| a + (b - a) * t;
    Color::new(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b), m(a.a, b.a))
}

/// brings the opacity of a whole layer down with it
pub fn fade(c: Color, a: f32) -> Color {
    alpha(c, c.a * a)
}

pub fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A rounded rectangle, possibly cut off above and below. Cutting keeps the
/// corners where they were, so a note sliding behind the keys stays one note.
#[derive(Clone, Copy)]
pub struct Shape {
    pub rect: Rect,
    /// corner radius at the top and at the bottom
    pub radius: (f32, f32),
    pub cut: (f32, f32),
    /// how much higher its right side stands than its left
    pub lean: f32,
}

impl Shape {
    pub fn new(rect: Rect, radius: f32) -> Self {
        Shape { rect, radius: (radius, radius), cut: (f32::MIN, f32::MAX), lean: 0.0 }
    }
    pub fn radii(rect: Rect, top: f32, bottom: f32) -> Self {
        Shape { radius: (top, bottom), ..Shape::new(rect, 0.0) }
    }
    pub fn cut(self, top: f32, bottom: f32) -> Self {
        Shape { cut: (top, bottom), ..self }
    }

    pub fn leaning(self, lean: f32) -> Self {
        Shape { lean, ..self }
    }

    /// where a height ends up at `x` once the shape leans
    fn leant(&self, x: f32, y: f32) -> f32 {
        y - self.lean * ((x - self.rect.x) / self.rect.w - 0.5)
    }

    fn limited(&self) -> (f32, f32) {
        let most = (self.rect.w / 2.0).min(self.rect.h / 2.0).max(0.0);
        (self.radius.0.clamp(0.0, most), self.radius.1.clamp(0.0, most))
    }

    /// how far the side has curved in at height `y`
    fn inset(&self, y: f32) -> f32 {
        let (top, bottom) = self.limited();
        let from_top = y - self.rect.y;
        let from_bottom = self.rect.y + self.rect.h - y;
        let curve = |r: f32, d: f32| {
            let d = (r - d).clamp(0.0, r);
            r - (r * r - d * d).max(0.0).sqrt()
        };
        if from_top < top {
            curve(top, from_top)
        } else if from_bottom < bottom {
            curve(bottom, from_bottom)
        } else {
            0.0
        }
    }

    /// the heights where the outline bends
    fn bends(&self, out: &mut Vec<f32>) {
        let (top, bottom) = self.limited();
        let r = self.rect;
        for (radius, edge, inward) in [(top, r.y, 1.0), (bottom, r.y + r.h, -1.0)] {
            out.push(edge);
            if radius > 0.0 {
                // nobody sees the corners of something this small
                let steps = (radius * 0.7).clamp(if radius < 3.0 { 2.0 } else { 4.0 }, 18.0) as usize;
                for i in 1..=steps {
                    let angle = i as f32 / steps as f32 * std::f32::consts::FRAC_PI_2;
                    out.push(edge + inward * radius * (1.0 - angle.cos()));
                }
            }
        }
    }

    fn rows(&self, stops: &[f32], also: &[f32]) -> Vec<f32> {
        let top = self.rect.y.max(self.cut.0);
        let bottom = (self.rect.y + self.rect.h).min(self.cut.1);
        if bottom <= top || self.rect.w <= 0.0 {
            return Vec::new();
        }
        let mut ys = vec![top, bottom];
        self.bends(&mut ys);
        ys.extend_from_slice(stops);
        ys.extend_from_slice(also);
        ys.retain(|y| (top..=bottom).contains(y));
        ys.sort_by(f32::total_cmp);
        ys.dedup();
        ys
    }

    /// fill with a colour that depends on height. `stops` are the heights
    /// where that colour changes pace
    pub fn fill_with(&self, stops: &[f32], color: impl Fn(f32) -> Color) {
        self.build(stops, color, None);
    }

    pub fn fill(&self, color: Color) {
        self.fill_with(&[], |_| color);
    }

    /// top colour to bottom colour
    pub fn gradient(&self, top: Color, bottom: Color) {
        let r = self.rect;
        self.fill_with(&[], |y| mix(top, bottom, (y - r.y) / r.h));
    }

    /// fill with the `source` part of a picture, given as 0..1 of its size
    pub fn picture(&self, texture: &Texture2D, source: Rect, tint: Color) {
        self.build(&[], |_| tint, Some((texture, source)));
    }

    fn build(&self, stops: &[f32], color: impl Fn(f32) -> Color, picture: Option<(&Texture2D, Rect)>) {
        let ys = self.rows(stops, &[]);
        let r = self.rect;
        let source = picture.map(|(_, source)| source).unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
        let uv = |x: f32, y: f32| (source.x + (x - r.x) / r.w * source.w, source.y + (y - r.y) / r.h * source.h);
        let mut vertices = Vec::with_capacity(ys.len() * 2);
        for &y in &ys {
            let inset = self.inset(y);
            let c = color(y);
            for x in [r.x + inset, r.x + r.w - inset] {
                let (u, v) = uv(x, y);
                vertices.push(Vertex::new(x, self.leant(x, y), 0.0, u, v, c));
            }
        }
        draw_mesh(&Mesh { indices: ladder(ys.len(), 0, 2), vertices, texture: picture.map(|(t, _)| t.clone()) });
    }

    /// an outline drawn inside the edge
    pub fn outline_with(&self, thickness: f32, stops: &[f32], color: impl Fn(f32) -> Color) {
        let r = self.rect;
        let t = thickness.min(r.w / 2.0).min(r.h / 2.0);
        let (top, bottom) = self.limited();
        let inner = Shape {
            rect: Rect::new(r.x + t, r.y + t, r.w - t * 2.0, r.h - t * 2.0),
            radius: ((top - t).max(0.0), (bottom - t).max(0.0)),
            cut: self.cut,
            lean: 0.0,
        };
        let (open, close) = (inner.rect.y, inner.rect.y + inner.rect.h);
        let mut also = Vec::new();
        inner.bends(&mut also);
        also.extend([open - 0.01, close + 0.01]);
        let ys = self.rows(stops, &also);
        let middle = r.x + r.w / 2.0;
        let mut vertices = Vec::with_capacity(ys.len() * 4);
        for &y in &ys {
            let c = color(y);
            let outer = self.inset(y);
            let hole = if y >= open && y <= close { inner.inset(y) + t } else { middle - r.x };
            for x in [r.x + outer, r.x + hole, r.x + r.w - hole, r.x + r.w - outer] {
                vertices.push(Vertex::new(x, self.leant(x, y), 0.0, 0.0, 0.0, c));
            }
        }
        let mut indices = ladder(ys.len(), 0, 4);
        indices.extend(ladder(ys.len(), 2, 4));
        draw_mesh(&Mesh { vertices, indices, texture: None });
    }

    pub fn outline(&self, thickness: f32, color: Color) {
        self.outline_with(thickness, &[], |_| color);
    }
}

/// triangles joining each pair of vertices to the pair below
fn ladder(rows: usize, first: usize, stride: usize) -> Vec<u16> {
    let mut out = Vec::with_capacity(rows * 6);
    for row in 1..rows {
        let a = ((row - 1) * stride + first) as u16;
        let b = (row * stride + first) as u16;
        out.extend([a, a + 1, b, b, a + 1, b + 1]);
    }
    out
}

/// the part of a picture that fills a box of another shape, as 0..1 of the
/// picture. What gets cropped comes a little more off the top than the bottom
pub fn cover(pic_w: f32, pic_h: f32, w: f32, h: f32) -> Rect {
    let scale = (w / pic_w).max(h / pic_h);
    let (part_w, part_h) = (w / scale / pic_w, h / scale / pic_h);
    Rect::new((1.0 - part_w) * 0.5, (1.0 - part_h) * 0.6, part_w, part_h)
}

/// a soft shadow under a rounded rectangle, `blur` wide
pub fn shadow(rect: Rect, radius: f32, blur: f32, color: Color) {
    let outline = |grow: f32| {
        let r = (radius + grow).max(1.0);
        let (x, y) = (rect.x - grow, rect.y - grow);
        let (w, h) = (rect.w + grow * 2.0, rect.h + grow * 2.0);
        let corners = [(x + w - r, y + r, -90.0f32), (x + w - r, y + h - r, 0.0), (x + r, y + h - r, 90.0), (x + r, y + r, 180.0)];
        corners.into_iter().flat_map(move |(cx, cy, from)| {
            (0..=6).map(move |i| {
                let angle = (from + i as f32 * 15.0).to_radians();
                (cx + r * angle.cos(), cy + r * angle.sin())
            })
        })
    };
    let shrink = (blur / 2.0).min(rect.w / 2.0 - 1.0).min(rect.h / 2.0 - 1.0).max(0.0);
    // from full strength inside to nothing outside, easing at both ends
    let rings: Vec<Vec<(f32, f32)>> = (0..=4).map(|i| outline(-shrink + (blur / 2.0 + shrink) * i as f32 / 4.0).collect()).collect();
    let around = rings[0].len();
    let mut vertices = vec![Vertex::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, 0.0, 0.0, 0.0, color)];
    for (i, ring) in rings.iter().enumerate() {
        let c = fade(color, 1.0 - smooth(0.0, 1.0, i as f32 / 4.0));
        vertices.extend(ring.iter().map(|&(x, y)| Vertex::new(x, y, 0.0, 0.0, 0.0, c)));
    }
    let mut indices = Vec::with_capacity(around * 27);
    for i in 0..around {
        let next = (i + 1) % around;
        indices.extend([0, 1 + i as u16, 1 + next as u16]);
        for ring in 0..4 {
            let (a, b) = (1 + ring * around, 1 + (ring + 1) * around);
            indices.extend([a + i, b + i, a + next, a + next, b + i, b + next].map(|n| n as u16));
        }
    }
    draw_mesh(&Mesh { vertices, indices, texture: None });
}

pub fn fill(x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
    Shape::new(Rect::new(x, y, w, h), radius).fill(color);
}

pub fn disc(cx: f32, cy: f32, r: f32, color: Color) {
    Shape::new(Rect::new(cx - r, cy - r, r * 2.0, r * 2.0), r).fill(color);
}

pub fn ring(cx: f32, cy: f32, r: f32, thickness: f32, color: Color) {
    Shape::new(Rect::new(cx - r, cy - r, r * 2.0, r * 2.0), r).outline(thickness, color);
}

/// A line through several points, one ribbon with round ends. A closed one
/// comes back to where it began.
pub fn stroke(points: &[Vec2], closed: bool, width: f32, color: Color) {
    let count = points.len();
    if count < 2 {
        return;
    }
    let half = width / 2.0;
    let way = |a: Vec2, b: Vec2| (b - a).normalize_or_zero();
    let mut vertices = Vec::with_capacity(count * 2 + 18);
    for (i, &p) in points.iter().enumerate() {
        let before = if i > 0 { Some(way(points[i - 1], p)) } else { closed.then(|| way(points[count - 1], p)) };
        let after = if i + 1 < count { Some(way(p, points[i + 1])) } else { closed.then(|| way(p, points[0])) };
        let along = (before.or(after).unwrap_or(Vec2::X) + after.or(before).unwrap_or(Vec2::X)).normalize_or_zero();
        // at a bend the edge is further away than half the width
        let reach = half / along.dot(after.or(before).unwrap_or(along)).max(0.5);
        for side in [-along.perp() * reach, along.perp() * reach] {
            vertices.push(Vertex::new(p.x + side.x, p.y + side.y, 0.0, 0.0, 0.0, color));
        }
    }
    let mut indices = ladder(count, 0, 2);
    if closed {
        let last = (count as u16 - 1) * 2;
        indices.extend([last, last + 1, 0, 0, last + 1, 1]);
    } else {
        for (tip, inward) in [(points[0], way(points[0], points[1])), (points[count - 1], way(points[count - 1], points[count - 2]))] {
            let centre = vertices.len() as u16;
            vertices.push(Vertex::new(tip.x, tip.y, 0.0, 0.0, 0.0, color));
            for i in 0..=6 {
                let out = Vec2::from_angle(std::f32::consts::FRAC_PI_2 + i as f32 / 6.0 * std::f32::consts::PI).rotate(inward) * half;
                vertices.push(Vertex::new(tip.x + out.x, tip.y + out.y, 0.0, 0.0, 0.0, color));
            }
            indices.extend((1..=6).flat_map(|i| [centre, centre + i, centre + i + 1]));
        }
    }
    draw_mesh(&Mesh { vertices, indices, texture: None });
}

/// the points of a path whose corners are rounded off by `radius`
pub fn rounded(points: &[Vec2], closed: bool, radius: f32) -> Vec<Vec2> {
    let count = points.len();
    let mut out = Vec::with_capacity(count * 6);
    for (i, &p) in points.iter().enumerate() {
        if !closed && (i == 0 || i == count - 1) {
            out.push(p);
            continue;
        }
        let (before, after) = (points[(i + count - 1) % count], points[(i + 1) % count]);
        let cut = |to: Vec2| p + (to - p).clamp_length_max(radius.min((to - p).length() / 2.0));
        let (from, to) = (cut(before), cut(after));
        for step in 0..=5 {
            let t = step as f32 / 5.0;
            out.push(from.lerp(p, t).lerp(p.lerp(to, t), t));
        }
    }
    out
}

/// Paint the ground back over the corners of a box, so whatever was drawn in
/// it seems to have round ones.
pub fn round_off(rect: Rect, radius: f32, ground: Color) {
    let r = rect;
    for (x, y, dx, dy) in [(r.x, r.y, 1.0, 1.0), (r.x + r.w, r.y, -1.0, 1.0), (r.x + r.w, r.y + r.h, -1.0, -1.0), (r.x, r.y + r.h, 1.0, -1.0)] {
        // a hair outside the box, to leave no fringe
        let mut vertices = vec![Vertex::new(x - dx * 0.5, y - dy * 0.5, 0.0, 0.0, 0.0, ground)];
        for i in 0..=10 {
            let angle = i as f32 / 10.0 * std::f32::consts::FRAC_PI_2;
            let (along, down) = (radius * (1.0 - angle.cos()), radius * (1.0 - angle.sin()));
            vertices.push(Vertex::new(x + dx * (along - 0.5 * (i == 0) as u8 as f32), y + dy * (down - 0.5 * (i == 10) as u8 as f32), 0.0, 0.0, 0.0, ground));
        }
        let indices = (1..=10).flat_map(|i| [0, i, i + 1]).collect();
        draw_mesh(&Mesh { vertices, indices, texture: None });
    }
}

/// any four-sided shape, corners in order round it
pub fn quad(corners: [Vec2; 4], color: Color) {
    draw_mesh(&Mesh {
        vertices: corners.iter().map(|p| Vertex::new(p.x, p.y, 0.0, 0.0, 0.0, color)).collect(),
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: None,
    });
}

/// a plain rectangle with a colour at each corner: top left, top right, bottom
/// left, bottom right
pub fn wash(rect: Rect, corners: [Color; 4]) {
    let r = rect;
    let at = |x: f32, y: f32, c| Vertex::new(x, y, 0.0, 0.0, 0.0, c);
    draw_mesh(&Mesh {
        vertices: vec![
            at(r.x, r.y, corners[0]),
            at(r.x + r.w, r.y, corners[1]),
            at(r.x, r.y + r.h, corners[2]),
            at(r.x + r.w, r.y + r.h, corners[3]),
        ],
        indices: vec![0, 1, 2, 2, 1, 3],
        texture: None,
    });
}

/// A grid of quads coloured by position, for shading that isn't straight. Sent
/// row by row: a mesh with too many corners would lose the end of itself.
pub fn field(rect: Rect, columns: usize, rows: usize, color: impl Fn(f32, f32) -> Color) {
    for j in 0..rows {
        let mut vertices = Vec::with_capacity((columns + 1) * 2);
        for i in 0..=columns {
            for row in [j, j + 1] {
                let (u, v) = (i as f32 / columns as f32, row as f32 / rows as f32);
                vertices.push(Vertex::new(rect.x + rect.w * u, rect.y + rect.h * v, 0.0, 0.0, 0.0, color(u, v)));
            }
        }
        draw_mesh(&Mesh { indices: ladder(columns + 1, 0, 2), vertices, texture: None });
    }
}

thread_local! {
    /// the part of the window that may be drawn on
    static CLIP: std::cell::Cell<Option<Rect>> = const { std::cell::Cell::new(None) };
    /// pixels to a point while something other than the window is drawn on
    static ELSEWHERE: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}

/// The last thing to draw before it all goes to the graphics chip: a point
/// that nobody sees, without a picture on it.
///
/// A font whose letters no longer fit gets a larger picture for them, and the
/// old one is deleted. The library remembers what it drew last, though not
/// that it is gone. Had that been the old picture, and the new one been given
/// its number, the letters would never arrive in it: all words turn into black
/// boxes and stay so.
pub fn let_go() {
    draw_rectangle(-4.0, -4.0, 1.0, 1.0, WHITE);
}

/// pixels to a point on whatever is being drawn on
pub fn pixels_per_point() -> f32 {
    ELSEWHERE.get().unwrap_or_else(screen_dpi_scale)
}

/// Draw into a picture instead of the window, at `scale` pixels to a point.
/// Read it from the bottom row up.
pub fn draw_into(target: &RenderTarget, scale: f32, draw: impl FnOnce()) {
    let (w, h) = (target.texture.width() / scale, target.texture.height() / scale);
    // either camera hands over what has been drawn before it
    let_go();
    set_camera(&Camera2D { target: vec2(w / 2.0, h / 2.0), zoom: vec2(2.0 / w, -2.0 / h), render_target: Some(target.clone()), ..Default::default() });
    ELSEWHERE.set(Some(scale));
    draw();
    let_go();
    ELSEWHERE.set(None);
    set_default_camera();
}

/// draw only inside `rect` until called again with `None`
pub fn clip(rect: Option<Rect>) {
    CLIP.set(rect);
    // the scissor counts real pixels, everything else counts points
    let scale = pixels_per_point();
    let area = rect.map(|r| {
        let (x, y) = ((r.x * scale).floor(), (r.y * scale).floor());
        let (right, bottom) = (((r.x + r.w) * scale).ceil(), ((r.y + r.h) * scale).ceil());
        (x as i32, y as i32, (right - x).max(0.0) as i32, (bottom - y).max(0.0) as i32)
    });
    // SAFETY: called from the drawing thread, between frames' begin and end
    unsafe { get_internal_gl() }.quad_gl.scissor(area);
}

/// draw something only inside `rect`, and only where drawing was allowed already
pub fn clip_to(rect: Rect, draw: impl FnOnce()) {
    let before = CLIP.get();
    let inside = before.map_or(Some(rect), |b| b.intersect(rect));
    if let Some(inside) = inside {
        clip(Some(inside));
        draw();
        clip(before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaning_lifts_the_right_side() {
        let shape = Shape::new(Rect::new(10.0, 0.0, 20.0, 50.0), 4.0).leaning(6.0);
        assert_eq!((shape.leant(10.0, 25.0), shape.leant(20.0, 25.0), shape.leant(30.0, 25.0)), (28.0, 25.0, 22.0));
    }

    #[test]
    fn a_cut_shape_keeps_its_corners() {
        let shape = Shape::new(Rect::new(0.0, 0.0, 40.0, 100.0), 10.0).cut(50.0, 200.0);
        let rows = shape.rows(&[], &[]);
        assert_eq!((rows[0], *rows.last().unwrap()), (50.0, 100.0));
        assert_eq!(shape.inset(50.0), 0.0, "straight where it was cut");
        assert!((shape.inset(100.0) - 10.0).abs() < 0.001, "round where it ends");
        assert!(shape.cut(200.0, 300.0).rows(&[], &[]).is_empty());
    }

    #[test]
    fn pictures_are_cropped_not_stretched() {
        let source = cover(2000.0, 1000.0, 1000.0, 1000.0);
        assert_eq!((source.w, source.h, source.x), (0.5, 1.0, 0.25));
        let source = cover(2000.0, 1000.0, 3440.0, 1440.0);
        assert!(source.h < 1.0 && (source.w - 1.0).abs() < 1e-6);
    }
}
