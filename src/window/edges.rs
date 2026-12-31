//! The edges of a window that has no frame around it: where it can be taken
//! hold of to make it larger or smaller.

use macroquad::miniquad::CursorIcon;

/// how near to an edge that is
const NEAR: f32 = 5.0;
/// and how much of an edge belongs to the corner
const CORNER: f32 = 14.0;

/// once around, in the order desktops count them in
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Edge {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

impl Edge {
    /// which one is here, in a window of this size?
    pub fn at(x: f32, y: f32, wide: f32, tall: f32) -> Option<Edge> {
        if x < 0.0 || y < 0.0 || x >= wide || y >= tall {
            return None;
        }
        let end = |at: f32, long: f32, near: f32| (at >= long - near) as i32 - (at < near) as i32;
        let (mut across, mut down) = (end(x, wide, NEAR), end(y, tall, NEAR));
        if down != 0 {
            across = end(x, wide, CORNER);
        } else if across != 0 {
            down = end(y, tall, CORNER);
        }
        Some(match (across, down) {
            (0, 0) => return None,
            (-1, -1) => Edge::TopLeft,
            (0, -1) => Edge::Top,
            (_, -1) => Edge::TopRight,
            (-1, 0) => Edge::Left,
            (_, 0) => Edge::Right,
            (-1, _) => Edge::BottomLeft,
            (0, _) => Edge::Bottom,
            _ => Edge::BottomRight,
        })
    }

    pub fn cursor(self) -> CursorIcon {
        match self {
            Edge::Top | Edge::Bottom => CursorIcon::NSResize,
            Edge::Left | Edge::Right => CursorIcon::EWResize,
            Edge::TopLeft | Edge::BottomRight => CursorIcon::NWSEResize,
            Edge::TopRight | Edge::BottomLeft => CursorIcon::NESWResize,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_pulled_by_its_edges_and_corners() {
        let at = |x, y| Edge::at(x, y, 1000.0, 600.0);
        assert_eq!((at(500.0, 0.0), at(500.0, 599.0), at(0.0, 300.0), at(999.0, 300.0)), (Some(Edge::Top), Some(Edge::Bottom), Some(Edge::Left), Some(Edge::Right)));
        // a corner is easier to hit than an edge is wide, from either side
        assert_eq!((at(10.0, 1.0), at(1.0, 10.0), at(990.0, 1.0), at(999.0, 10.0)), (Some(Edge::TopLeft), Some(Edge::TopLeft), Some(Edge::TopRight), Some(Edge::TopRight)));
        assert_eq!((at(1.0, 590.0), at(990.0, 599.0)), (Some(Edge::BottomLeft), Some(Edge::BottomRight)));
        // the page itself, and what isn't the window at all
        assert_eq!((at(10.0, 10.0), at(500.0, 300.0), at(-1.0, 300.0), at(1000.0, 300.0)), (None, None, None, None));
        assert_eq!(Edge::Left as i32, 7);
        assert_eq!((Edge::Left.cursor(), Edge::Top.cursor()), (CursorIcon::EWResize, CursorIcon::NSResize));
    }
}
